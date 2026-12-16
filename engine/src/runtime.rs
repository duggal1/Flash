use crate::commands::{self, Command};
use crate::{
    planner::{prompt, Session},
    speech::{Detector, Edge, Phrases},
    voice::{Ear, Voice},
    *,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        atomic::AtomicU64,
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
struct Outcome {
    note: String,
    can_continue: bool,
}
impl Outcome {
    fn interrupted(note: impl Into<String>) -> Self {
        Self {
            note: note.into(),
            can_continue: false,
        }
    }
}
struct Record {
    id: u64,
    goal: String,
    reply: String,
    status: String,
    running: bool,
    mode: Mode,
}
pub trait Host: Send + Sync + 'static {
    fn emit(&self, data: Value);
    fn native(&self, command: Value) -> Result<Value>;
    fn pcm(&self, x: &[f32]) -> bool;
}
struct Phrase {
    task: u64,
    epoch: u64,
    words: String,
}
struct Frame {
    data: [f32; 512],
    at: Instant,
    len: usize,
    rate: i32,
    generation: u64,
    route: u64,
}
pub struct Runtime {
    numbered: Mutex<Option<(Scene, Instant)>>,
    prefs: Mutex<(String, String)>,
    paused: AtomicBool,
    dictating: AtomicBool,
    configured: AtomicBool,
    listening_wanted: AtomicBool,
    dispatch: Mutex<()>,
    ledger: Mutex<VecDeque<Record>>,
    direct: SyncSender<(u64, Arc<AtomicBool>, String, String)>,
    playback: Mutex<Option<Instant>>,
    capture_lock: Mutex<()>,

    host: Arc<dyn Host>,
    root: PathBuf,
    jobs: Jobs,
    serial: AtomicU64,
    pending: Mutex<HashMap<u64, (Instant, SyncSender<bool>)>>,
    lease: Mutex<()>,
    spare: Mutex<Option<Session>>,
    project: Mutex<Option<PathBuf>>,
    speaker: Mutex<Option<SyncSender<Phrase>>>,
    listener: Mutex<Option<capture::Input>>,
    muted: Mutex<HashSet<u64>>,
    active: AtomicU64,
    epoch: AtomicU64,
    spoken: AtomicBool,
    mic: AtomicBool,
    mic_gen: AtomicU64,
    route: AtomicU64,
    male: AtomicBool,
    sensitivity: AtomicU64,
}
impl Runtime {
    pub fn new(host: Arc<dyn Host>, root: PathBuf) -> Arc<Self> {
        let (direct, rx) = mpsc::sync_channel(32);
        let engine = Arc::new(Self {
            numbered: Mutex::default(),
            prefs: Mutex::new(("haiku".into(), "Be concise and direct.".into())),
            paused: AtomicBool::new(false),
            dictating: AtomicBool::new(false),
            configured: AtomicBool::new(false),
            listening_wanted: AtomicBool::new(true),
            dispatch: Mutex::default(),
            ledger: Mutex::default(),
            direct,
            playback: Mutex::default(),
            capture_lock: Mutex::default(),
            host,
            root,
            jobs: Jobs::default(),
            serial: AtomicU64::new(1),
            pending: Mutex::default(),
            lease: Mutex::default(),
            spare: Mutex::default(),
            project: Mutex::default(),
            speaker: Mutex::default(),
            listener: Mutex::default(),
            muted: Mutex::default(),
            active: AtomicU64::new(0),
            epoch: AtomicU64::new(1),
            spoken: AtomicBool::new(true),
            mic: AtomicBool::new(false),
            mic_gen: AtomicU64::new(1),
            route: AtomicU64::new(1),
            male: AtomicBool::new(false),
            sensitivity: AtomicU64::new(70),
        });
        let weak = Arc::downgrade(&engine);
        thread::spawn(move || {
            while let Ok((id, flag, kind, value)) = rx.recv() {
                let Some(app) = weak.upgrade() else { break };
                let res = app.direct_action(id, &flag, &kind, &value);
                app.complete(id, &flag, res);
            }
        });
        engine
    }
    fn id(&self) -> u64 {
        self.serial.fetch_add(1, Ordering::Relaxed)
    }
    fn emit(&self, id: u64, kind: &str, value: impl Serialize) {
        let event = json!({"id":id,"kind":kind,"value":value});
        if id != 0 {
            let mut rows = self.ledger.lock().unwrap();
            if kind == "begin" {
                if rows.len() >= 40 {
                    if let Some(n) = rows.iter().position(|r| !r.running) {
                        rows.remove(n);
                    }
                }
                rows.push_back(Record {
                    id,
                    goal: event["value"]["goal"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    reply: String::new(),
                    status: "Starting".into(),
                    running: true,
                    mode: serde_json::from_value(event["value"]["mode"].clone())
                        .unwrap_or(Mode::Chat),
                });
            } else if let Some(row) = rows.iter_mut().find(|r| r.id == id) {
                let v = event["value"].as_str().unwrap_or_default();
                match kind {
                    "delta" if row.reply.len() < 16000 => row.reply.push_str(v),
                    "status" | "receipt" => row.status = v.into(),
                    "end" | "error" => {
                        row.status = v.into();
                        row.running = false
                    }
                    _ => (),
                }
            }
        }
        self.host.emit(event)
    }
    fn status(&self, id: u64, text: &str) {
        self.emit(id, "status", text);
    }
    pub fn warm(self: &Arc<Self>, model: String) {
        if model.is_empty()
            || model.starts_with('-')
            || model.len() > 100
            || !model
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        {
            return;
        }
        let app = self.clone();
        thread::spawn(move || {
            let mut slot = app.spare.lock().unwrap();
            if slot.as_mut().is_some_and(|s| s.model == model && s.alive()) {
                return;
            }
            *slot = Session::start(&model, None).ok();
            app.emit(0, "claude", slot.is_some());
        });
    }
    pub fn choose(&self) -> Result<String> {
        let path = self.host.native(json!({"cmd":"choose"}))?;
        let path = PathBuf::from(path.as_str().ok_or("No directory selected")?);
        if !path.is_dir() {
            return Err("Choose a project folder".into());
        }
        let title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        std::fs::write(
            self.root.join("trusted-folder"),
            path.to_string_lossy().as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        *self.project.lock().unwrap() = Some(path);
        Ok(title)
    }
    pub fn submit(self: &Arc<Self>, request: Request) -> Result<Vec<u64>> {
        self.submit_to(request, String::new(), None)
    }
    fn submit_to(
        self: &Arc<Self>,
        request: Request,
        app_name: String,
        parent: Option<&AtomicBool>,
    ) -> Result<Vec<u64>> {
        let gate = self.dispatch.lock().unwrap();
        if parent.is_some_and(|f| f.load(Ordering::Acquire)) {
            return Err("Stopped".into());
        }
        request.validate()?;
        let dir = if request.mode == Mode::Code {
            Some(
                self.project
                    .lock()
                    .unwrap()
                    .clone()
                    .ok_or("Choose a project first.")?,
            )
        } else {
            None
        };
        let ids: Vec<u64> = (0..request.agents).map(|_| self.id()).collect();
        let flags = self.jobs.reserve(&ids)?;
        drop(gate);
        let group = self.id();
        for (i, (&id, stop)) in ids.iter().zip(flags).enumerate() {
            let app = self.clone();
            let r = request.clone();
            let project = dir.clone();
            let target = app_name.clone();
            self.emit(
                id,
                "begin",
                json!({"group":group,"goal":r.goal,"agent":i+1,"count":r.agents,"mode":r.mode}),
            );
            thread::spawn(move || {
                let answer = app.run(id, &r, i, project, &stop, &target);
                if stop.load(Ordering::Acquire) && r.mode == Mode::Route {
                    app.emit(id, "end", "Request stopped");
                    app.jobs.finish(id);
                } else {
                    app.complete(id, &stop, answer.map(|outcome| outcome.note));
                }
            });
        }
        Ok(ids)
    }
    fn run(
        self: &Arc<Self>,
        id: u64,
        r: &Request,
        i: usize,
        project: Option<PathBuf>,
        stop: &AtomicBool,
        target: &str,
    ) -> Result<Outcome> {
        let mut unresolved = false;
        let mut history = vec![];
        let mut seen = HashSet::new();
        let valid = || {
            if stop.load(Ordering::Acquire) {
                Err("Stopped".to_string())
            } else {
                Ok(())
            }
        };
        let mut waits = 0;
        let mut stale = 0;
        for step in 0usize.. {
            if step > 0
                && step % 32 == 0
                && !self.review(id, "Continue this task for another 32 steps?", stop)
            {
                return Ok(Outcome::interrupted("Continuation declined or expired"));
            }
            if history.len() > 12 {
                history.remove(0);
            }
            valid()?;
            let desktop = matches!(r.mode, Mode::Control | Mode::Guide);
            let scene: Scene = if desktop {
                self.status(id, "Reading window");
                serde_json::from_value(self.host.native(json!({"cmd":"scene","app":target}))?)
                    .map_err(|e| e.to_string())?
            } else {
                Scene::default()
            };
            valid()?;
            self.status(
                id,
                if project.is_some() {
                    "Reviewing project"
                } else {
                    "Thinking"
                },
            );
            let spare = if project.is_none() {
                self.spare
                    .try_lock()
                    .ok()
                    .and_then(|mut slot| slot.take())
                    .filter(|s| s.model == r.model)
            } else {
                None
            };
            let session = match spare.and_then(|mut s| s.alive().then_some(s)) {
                Some(s) => s,
                _ => Session::start(&r.model, project.as_deref())?,
            };
            if project.is_none() {
                self.warm(r.model.clone())
            }
            let mut phrase = Phrases::default();
            let epoch = self.epoch.load(Ordering::Acquire);
            let speak = |words: String| {
                if !self.spoken.load(Ordering::Acquire)
                    || !r.speak
                    || stop.load(Ordering::Acquire)
                    || i != 0
                    || self.epoch.load(Ordering::Acquire) != epoch
                {
                    return;
                }
                if let Some(tx) = self.speaker.lock().unwrap().as_ref() {
                    if tx
                        .try_send(Phrase {
                            task: id,
                            epoch,
                            words,
                        })
                        .is_err()
                    {
                        self.emit(id, "audio", "Speech queue full. Caption retained.")
                    }
                }
            };
            let mut output = String::new();
            let (action, order) = session.plan(
                &prompt(r, &scene, &history, i),
                project.is_some(),
                r.mode == Mode::Route,
                stop,
                |text| {
                    if !stop.load(Ordering::Acquire) {
                        self.emit(id, "delta", text);
                        output.push_str(text);
                        if project.is_none() {
                            phrase.push(text, speak)
                        }
                    }
                },
            )?;
            phrase.flush(speak);
            valid()?;
            if let Some(dir) = project.as_ref() {
                return proposals::save(&self.root, dir, id, &output).map(|note| Outcome {
                    note,
                    can_continue: true,
                });
            }
            if let Action::Batch { tasks } = action {
                let children = commands::expand(r, &tasks)?;
                return self
                    .coordinate(id, children, order, stop)
                    .map(|note| Outcome {
                        note,
                        can_continue: true,
                    });
            }
            let preview = action.preview(r.mode, &scene)?;
            match &action {
                Action::Finish => {
                    if unresolved {
                        return Ok(Outcome::interrupted(
                            "Action unconfirmed. Check the destination.",
                        ));
                    }
                    return Ok(Outcome {
                        note: if history.is_empty() {
                            "Answered"
                        } else {
                            "Finished planning"
                        }
                        .into(),
                        can_continue: !desktop || !history.is_empty() || !output.trim().is_empty(),
                    });
                }
                Action::Ask { question } => return Ok(Outcome::interrupted(question.clone())),
                Action::Wait => {
                    waits += 1;
                    if waits > 6 {
                        return Err("The app did not respond. No action repeated.".into());
                    }
                    thread::sleep(Duration::from_millis(250));
                    history.push(format!("Waited at step {}", step + 1));
                    continue;
                }
                _ => {}
            }
            if !matches!(action, Action::Scroll { .. } | Action::Point { .. })
                && !seen.insert(preview.clone())
            {
                return Err("Repeated operation blocked. Check the destination.".into());
            }
            let pointing = matches!(action, Action::Point { .. });
            let inspect_after = matches!(action, Action::Press { .. } | Action::Open { .. });
            waits = 0;
            let permit = Permit::new(action, scene);
            if !pointing && !self.review(id, &preview, stop) {
                return Ok(Outcome::interrupted("Approval declined or expired"));
            }
            valid()?;
            self.status(id, "Checking target");
            let result = {
                let _guard = self.lease.lock().unwrap();
                permit.commit(stop, |op, ticket| {
                    self.host
                        .native(json!({"cmd":"apply","action":op,"ticket":ticket}))
                })
            };
            let result = match result {
                Err(e)
                    if stale < 2
                        && (e == "Window changed. No input sent."
                            || e == "Target changed. Nothing sent.") =>
                {
                    stale += 1;
                    seen.remove(&preview);
                    history.push(e);
                    continue;
                }
                other => other?,
            };
            valid()?;
            let note = result["note"].as_str().unwrap_or("Unverified").to_string();
            self.emit(id, "receipt", &note);
            if pointing {
                return Ok(Outcome {
                    note,
                    can_continue: result["verified"] == true,
                });
            }
            if inspect_after && result["verified"] != true {
                unresolved = true;
                history.push(format!("Unconfirmed {preview}. {note}. Verify against new scene before continuing. Never repeat."));
                thread::sleep(Duration::from_millis(320));
                continue;
            }
            if result["verified"] != true {
                return Ok(Outcome::interrupted(format!("Unconfirmed · {note}")));
            }
            history.push(format!("{preview}: {note}"));
        }
        unreachable!()
    }
    pub fn approve(&self, grant: u64, allow: bool) -> Result<()> {
        self.pending
            .lock()
            .unwrap()
            .remove(&grant)
            .ok_or("Review expired")?
            .1
            .try_send(allow)
            .map_err(|_| "Review closed".into())
    }
    pub fn hush(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
        let _ = self.host.native(json!({"cmd":"silence"}));
    }
    pub fn stop(&self, task: Option<u64>) {
        {
            let _guard = self.dispatch.lock().unwrap();
            self.jobs.stop(task);
        }
        if let Some(id) = task {
            self.muted.lock().unwrap().insert(id);
            if self.active.load(Ordering::Acquire) == id {
                let _ = self.host.native(json!({"cmd":"silence"}));
            }
        } else {
            self.hush();
            self.numbered.lock().unwrap().take();
            self.dictating.store(false, Ordering::Release);
            self.emit(0, "dictating", false);
            let _ = self.host.native(json!({"cmd":"hide"}));
        }
    }
    pub fn settings(&self, male: bool, sensitivity: u64, spoken: bool) {
        self.spoken.store(spoken, Ordering::Release);
        self.male.store(male, Ordering::Release);
        self.sensitivity
            .store(sensitivity.min(100), Ordering::Release);
    }
    pub fn microphone(&self, on: bool) -> Result<()> {
        let _guard = self.capture_lock.lock().unwrap();
        self.listening_wanted.store(on, Ordering::Release);
        self.set_capture(on)
    }
    fn set_capture(&self, on: bool) -> Result<()> {
        if on && self.listener.lock().unwrap().is_none() {
            return Err("Speech recognition is starting.".into());
        }
        self.mic.store(false, Ordering::Release);
        self.mic_gen.fetch_add(1, Ordering::AcqRel);
        let route = self.route.fetch_add(1, Ordering::AcqRel) + 1;
        if let Err(e) = self.host.native(json!({"cmd":"mic","on":on})) {
            self.emit(0, "mic", false);
            return Err(e);
        }
        if let Some(input) = self.listener.lock().unwrap().as_ref() {
            let _ = input.heartbeat.try_send((route, false));
        }
        self.mic.store(on, Ordering::Release);
        if !on {
            self.emit(0, "mic", false);
        }
        Ok(())
    }
    pub fn audio(&self, x: &[f32], rate: i32) {
        let generation = self.mic_gen.load(Ordering::Acquire);
        let route = self.route.load(Ordering::Acquire);
        if !x.is_empty() && self.mic.load(Ordering::Acquire) && (8000..=96000).contains(&rate) {
            if let Ok(tx) = self.listener.try_lock() {
                if let Some(tx) = tx.as_ref() {
                    let _ = tx.heartbeat.try_send((route, true));
                    for samples in x.chunks(512) {
                        let mut frame = Frame {
                            data: [0.; 512],
                            at: Instant::now(),
                            len: samples.len(),
                            rate,
                            generation,
                            route,
                        };
                        frame.data[..frame.len].copy_from_slice(samples);
                        if tx.frames.try_send(frame).is_err() {
                            self.mic_gen.fetch_add(1, Ordering::AcqRel);
                            break;
                        }
                    }
                }
            }
        }
    }
    pub fn start_voice(self: &Arc<Self>, role: String) {
        let app = self.clone();
        thread::spawn(move || {
            if !matches!(role.as_str(), "listen" | "speak") {
                return;
            }
            let result = app.setup_voice(&role);
            if let Err(e) = result {
                if role == "listen" {
                    *app.listener.lock().unwrap() = None;
                    let _ = app.microphone(false);
                }
                app.emit(0, &role, json!({"error":e}));
            }
        });
    }
    fn setup_voice(self: &Arc<Self>, role: &str) -> Result<()> {
        if role == "speak" {
            let folder = assets::install(&self.root, role, |done, total, downloading| {
                self.emit(
                    0,
                    role,
                    json!({"done":done,"total":total,"downloading":downloading}),
                )
            })?;
            self.emit(0, role, json!({"loading":true}));
            let mut voice = Voice::open(&folder)?;
            voice.run("Ready.", self.male.load(Ordering::Acquire), &mut |_| true)?;
            let (tx, rx) = mpsc::sync_channel::<Phrase>(24);
            *self.speaker.lock().unwrap() = Some(tx);
            self.emit(0, role, json!({"ready":true}));
            for msg in rx {
                let valid = || {
                    self.epoch.load(Ordering::Acquire) == msg.epoch
                        && !self.muted.lock().unwrap().contains(&msg.task)
                };
                if !valid() {
                    continue;
                }
                self.active.store(msg.task, Ordering::Release);
                if let Err(e) =
                    voice.run(&msg.words, self.male.load(Ordering::Acquire), &mut |data| {
                        if data.is_empty() {
                            return valid();
                        }
                        let started = Instant::now();
                        while valid() {
                            if started.elapsed() > Duration::from_secs(2) {
                                self.emit(msg.task, "audio", "Audio output stopped responding.");
                                return false;
                            }
                            if self.host.pcm(data) {
                                *self.playback.lock().unwrap() = Some(Instant::now());
                                return true;
                            }
                            thread::sleep(Duration::from_millis(10))
                        }
                        false
                    })
                {
                    self.emit(msg.task, "audio", e)
                }
            }
        } else {
            // A fixed queue absorbs initial model warmup. Never execute stale audio.
            let (tx, rx) = mpsc::sync_channel::<Frame>(1024);
            let (heartbeat, watch) = mpsc::sync_channel(8);
            *self.listener.lock().unwrap() = Some(capture::Input {
                frames: tx,
                heartbeat,
            });
            self.monitor(watch);
            let mut ear = recognition::Recognition::load(self)?;
            self.emit(0, role, json!({"ready":true}));
            let mut echo = false;
            let mut review_at_start = None;
            let mut utterance_start = Instant::now();
            let mut detector = Detector::default();
            let mut ring = VecDeque::<f32>::new();
            let mut last = 0;
            let mut old_rate = 0;
            let mut active = false;
            let mut meter = Instant::now();
            let mut last_route = 0;
            let mut lost_audio = false;
            let mut quiet = 0;
            while let Ok(frame) = rx.recv() {
                if frame.generation != self.mic_gen.load(Ordering::Acquire)
                    || frame.at.elapsed() > Duration::from_secs(3)
                {
                    lost_audio = true;
                    quiet = 0;
                    continue;
                }
                if last != frame.generation || old_rate != frame.rate || last_route != frame.route {
                    if active {
                        ear.reset(self)?;
                        self.emit(0, "partial", "");
                        lost_audio = true;
                        quiet = 0;
                    }
                    last_route = frame.route;
                    last = frame.generation;
                    old_rate = frame.rate;
                    active = false;
                    ring.clear();
                    detector = Detector::default();
                }
                if !active {
                    ear.boundary(self);
                }
                let data = &frame.data[..frame.len];
                let rate = frame.rate;
                let (edge, level) = detector.feed(
                    data,
                    rate as u32,
                    self.sensitivity.load(Ordering::Acquire) as f32 / 100.,
                );
                if meter.elapsed().as_millis() > 65 {
                    self.emit(0, "level", level);
                    meter = Instant::now()
                }
                if lost_audio {
                    if active {
                        ear.reset(self)?;
                        self.emit(0, "partial", "");
                    }
                    active = false;
                    ring.clear();
                    quiet = if level < 0.24 { quiet + data.len() } else { 0 };
                    if quiet >= rate as usize / 4 {
                        lost_audio = false;
                        detector = Detector::default();
                        self.notice("Audio was interrupted. Please repeat.");
                    }
                    continue;
                }
                if !active {
                    ring.extend(data);
                    while ring.len() > rate as usize / 3 {
                        ring.pop_front();
                    }
                    if edge != Edge::Start {
                        continue;
                    }
                    // Include the entire pre-roll. Decoder backlog must never
                    // give a new grant authority over previously captured speech.
                    utterance_start = frame
                        .at
                        .checked_sub(Duration::from_secs_f64(ring.len() as f64 / rate as f64))
                        .unwrap_or(frame.at);
                    review_at_start = self.single_review();
                    echo = self
                        .playback
                        .lock()
                        .unwrap()
                        .is_some_and(|t| t.elapsed().as_millis() < 700);
                    self.hush();
                    active = true;
                }
                let input = if edge == Edge::Start {
                    // Supply the streaming encoder with left context even on the first callback.
                    let minimum = rate as usize * 320 / 1000;
                    if ring.len() < minimum {
                        let missing = minimum - ring.len();
                        ring.resize(minimum, 0.);
                        ring.rotate_right(missing);
                    }
                    ring.make_contiguous() as &[f32]
                } else {
                    data
                };
                let end = edge == Edge::End;
                let text = if end && detector.noisy_tail(rate as u32) {
                    ear.finish_in_noise(self, input, rate)?
                } else {
                    ear.push(self, input, rate, end)?
                };
                ring.clear();
                if self.mic_gen.load(Ordering::Acquire) == last {
                    if let Some(t) = text {
                        self.emit(0, if end { "transcript" } else { "partial" }, &t);
                        if end && self.mic.load(Ordering::Acquire) {
                            let cmd = commands::parse(&t, false, false);
                            if !echo
                                || matches!(
                                    cmd,
                                    Command::Stop(_)
                                        | Command::Hush
                                        | Command::Mute
                                        | Command::Pause
                                )
                            {
                                if let Err(e) =
                                    self.hear_captured(&t, review_at_start, utterance_start)
                                {
                                    self.notice(&e)
                                }
                            } else {
                                self.emit(0, "notice", "Playback interrupted. Please repeat.")
                            }
                        }
                    } else if end {
                        self.emit(0, "partial", "")
                    }
                }
                if end {
                    active = false
                }
            }
        }
        Ok(())
    }
}

#[path = "batch.rs"]
mod batch;
#[path = "supervisor.rs"]
mod supervisor;

#[path = "recognition.rs"]
mod recognition;

#[path = "capture.rs"]
mod capture;

#[path = "grounding.rs"]
mod grounding;

//! Flash's state. Hearing and speaking live in `hearing.rs`, the work itself in `agent.rs`.
use crate::{
    assets, brain,
    control,
    proposals,
    speech::{self, Detector, Edge},
    voice::{voice_index, Ear, Voice, VOICES},
    Result,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

#[path = "agent.rs"]
mod agent;
#[path = "hearing.rs"]
mod hearing;
#[path = "recognition.rs"]
mod recognition;
#[path = "memory.rs"]
mod memory;
#[path = "reviews.rs"]
mod reviews;
#[path = "room.rs"]
mod room;
#[path = "shell.rs"]
mod shell;

pub trait Host: Send + Sync + 'static {
    fn emit(&self, data: Value);
    fn native(&self, command: Value) -> Result<Value>;
    /// Queues speech. Returns the seconds of speech still to play, or a negative number when
    /// the speaker failed.
    fn pcm(&self, x: &[f32]) -> f64;
}

enum Inbox {
    Request(Said),
    Reschedule,
}

/// One thing the person said, or a request Flash saved for later.
struct Said {
    words: String,
    stops: u64,
    parent: Option<agent::Parent>,
    queued: Instant,
    /// The question that was open when they began to speak. Only that one can be answered.
    question: Option<u64>,
}
/// A yes or no Flash is waiting for.
struct Question {
    grant: u64,
    text: String,
    asked: Instant,
    reply: SyncSender<bool>,
}
struct Phrase {
    cancelled: Option<Arc<AtomicBool>>,
    queued: Instant,
    progress: bool,
    task: u64,
    epoch: u64,
    words: String,
    // A preview names its voice. Replies use the saved one.
    preview: Option<usize>,
}
struct Frame {
    data: [f32; 512],
    at: Instant,
    len: usize,
    rate: i32,
    generation: u64,
    stops: u64,
    gap: bool,
}

/// Their newest request, and whether anything came of it yet.
struct LastSaid {
    words: String,
    at: Instant,
    spoke: Option<Instant>,
    worked: bool,
}

pub struct Runtime {
    host: Arc<dyn Host>,
    root: PathBuf,
    brain: Arc<brain::Brain>,
    serial: AtomicU64,
    activity: AtomicU64,

    inbox: Sender<Inbox>,
    /// What each task said lately, so no other task says it again.
    told: Mutex<VecDeque<(u64, String, Instant)>>,
    /// Tabs Flash opened, by the browser's own number, with the address each was opened for.
    pages: Mutex<Vec<(String, String)>>,
    workers: usize,
    stops: AtomicU64,
    /// The requests being worked on now, oldest first.
    changed: Condvar,
    live: Mutex<Vec<agent::Live>>,
    unfinished: Mutex<VecDeque<(u64, agent::checklist::Checklist)>>,
    permission_setup: AtomicUsize,
    /// The front task owns physical input. Waiters keep their arrival order.
    hands: Mutex<VecDeque<u64>>,
    handed: Condvar,
    /// The task that used them last. Another one brings its own window back first.
    last_hands: AtomicU64,
    /// The windows that were laid out beside each other last.
    tiled: Mutex<Vec<(i64, u64)>>,
    question: Mutex<Option<Question>>,
    last_said: Mutex<Option<LastSaid>>,
    partial_at: Mutex<Option<Instant>>,
    jobs: Mutex<HashMap<u64, Arc<AtomicBool>>>,
    project: Mutex<Option<PathBuf>>,
    reviews: Mutex<Option<Arc<reviews::Reviews>>>,
    review_mode: AtomicBool,
    review_lifecycle: Mutex<()>,
    /// Held while the saved reminders are read and written.
    dates: Mutex<()>,

    paused: AtomicBool,
    dictating: AtomicBool,
    configured: AtomicBool,
    listening_wanted: AtomicBool,
    capture_lock: Mutex<()>,
    mic: AtomicBool,
    /// The pill's pause: the microphone stays open, so listening again is instant, but every
    /// sample is dropped before anything hears it.
    deaf: AtomicBool,
    mic_gen: AtomicU64,
    /// The echo canceller runs, so Flash's own voice never reaches the recognizer.
    cancelling: AtomicBool,
    /// Audio was lost between the device and the recognizer. Shown, never hidden.
    gap: AtomicBool,
    /// The person allowed Flash to hear the Mac's own sound.
    mac_sound: AtomicBool,
    sensitivity: AtomicU64,
    listener: Mutex<Option<SyncSender<Frame>>>,

    speaker: Mutex<Option<SyncSender<Phrase>>>,
    spoken: AtomicBool,
    previewing: AtomicBool,
    voice: AtomicUsize,
    epoch: AtomicU64,
    /// When the speech already queued finishes playing.
    playback: Mutex<Option<Instant>>,
    /// What Flash said lately, to tell its own voice from the person's.
    uttered: Mutex<String>,
    /// What the Mac itself is playing.
    room: room::Room,
    /// Sounds that are not words (`sounds.rs`): the streaming ear, what it knows, and a sound being learned.
    ear: Mutex<crate::sounds::Ear>,
    sounds: Mutex<Vec<(String, crate::sounds::Code)>>,
    learning: Mutex<Option<mpsc::Sender<crate::sounds::Code>>>,
}

impl Runtime {
    fn recorder(root: &std::path::Path, model: &str) -> Result<()> {
        let name = std::process::Command::new("/bin/date").arg("+%Y-%m-%d %H.%M.%S").output().map_err(|e| e.to_string())?;
        crate::trace::start(root.join("recordings").join(String::from_utf8_lossy(&name.stdout).trim()), brain::about(model))
    }
    /// The flight recorder, on or off from now on and at every launch. `None` only asks.
    pub fn recording(&self, on: Option<bool>) -> Result<bool> {
        let switch = self.root.join("recordings/on");
        match on {
            Some(true) if !crate::trace::on() => {
                Self::recorder(&self.root, self.planner())?;
                std::fs::write(&switch, "").map_err(|e| e.to_string())?;
            }
            Some(false) => {
                let _ = std::fs::remove_file(&switch);
                crate::trace::stop();
            }
            _ => {}
        }
        Ok(crate::trace::on())
    }
    pub fn new(host: Arc<dyn Host>, root: PathBuf) -> Arc<Self> {
        Self::with_brain(host, root, Arc::default())
    }
    pub fn planner(&self) -> &'static str { self.brain.model() }

    /// A suspended task can resume as soon as the scheduler starts.
    pub fn with_brain(host: Arc<dyn Host>, root: PathBuf, brain: Arc<brain::Brain>) -> Arc<Self> {
        let known_sounds = crate::sounds::load(&std::fs::read_to_string(root.join("sounds.txt")).unwrap_or_default());
        let (inbox, rx) = mpsc::channel();
        let host: Arc<dyn Host> = Arc::new(crate::trace::Traced(host));
        // Test runs name a folder. The app follows the person's own switch.
        if let Some(folder) = std::env::var_os("FLASH_TRACE") {
            if let Err(why) = crate::trace::start(folder.into(), brain::about(brain.model())) { eprintln!("{why}"); }
        } else if root.join("recordings/on").is_file() {
            let _ = Self::recorder(&root, brain.model());
        }
        let app = Arc::new(Self {
            host,
            root,
            brain,
            serial: AtomicU64::new(1),
            activity: AtomicU64::new(0),
            inbox,
            // CLI requests mostly wait for I/O. Leave room for simultaneous speech
            // even on machines reporting very few available cores.
            told: Mutex::default(),
            pages: Mutex::default(),
            workers: thread::available_parallelism().map_or(6, usize::from).max(6),
            stops: AtomicU64::new(0),
            changed: Condvar::new(),
            live: Mutex::default(),
            unfinished: Mutex::default(),
            permission_setup: AtomicUsize::new(0),
            hands: Mutex::default(),
            handed: Condvar::new(),
            last_hands: AtomicU64::new(0),
            question: Mutex::default(),
            last_said: Mutex::default(),
            tiled: Mutex::default(),
            partial_at: Mutex::default(),
            jobs: Mutex::default(),
            project: Mutex::default(),
            reviews: Mutex::default(),
            review_mode: AtomicBool::new(false),
            review_lifecycle: Mutex::default(),
            dates: Mutex::default(),
            paused: AtomicBool::new(false),
            dictating: AtomicBool::new(false),
            configured: AtomicBool::new(false),
            listening_wanted: AtomicBool::new(true),
            capture_lock: Mutex::default(),
            mic: AtomicBool::new(false),
            deaf: AtomicBool::new(false),
            mic_gen: AtomicU64::new(1),
            cancelling: AtomicBool::new(false),
            gap: AtomicBool::new(false),
            mac_sound: AtomicBool::new(false),
            sensitivity: AtomicU64::new(70),
            listener: Mutex::default(),
            speaker: Mutex::default(),
            previewing: AtomicBool::new(false),
            spoken: AtomicBool::new(true),
            voice: AtomicUsize::new(0),
            epoch: AtomicU64::new(1),
            playback: Mutex::default(),
            uttered: Mutex::default(),
            room: room::Room::default(),
            ear: Mutex::default(),
            sounds: Mutex::new(known_sounds),
            learning: Mutex::default(),
        });
        let weak = Arc::downgrade(&app);
        thread::spawn(move || agent::work(weak, rx));
        app
    }
    // Allocate while the task list is locked. Native delivery can arrive out of order.
    fn next_activity(&self) -> u64 {
        self.activity.fetch_add(1, Ordering::AcqRel) + 1
    }
    fn working(&self, on: bool, revision: u64) {
        if self.activity.load(Ordering::Acquire) == revision {
            let _ = self.host.native(json!({"cmd":"working","on":on,"revision":revision}));
        }
    }
    fn id(&self) -> u64 {
        self.serial.fetch_add(1, Ordering::Relaxed)
    }
    fn emit(&self, id: u64, kind: &str, value: impl Serialize) {
        let event = json!({"id":id,"kind":kind,"value":value});
        self.host.emit(event)
    }
    /// Shown on the pill, never spoken. Speech is for answers, blockers and questions.
    pub(super) fn notice(&self, text: &str) {
        self.emit(0, "notice", text);
    }

    // MARK: Words

    pub fn hear(self: &Arc<Self>, text: &str) -> Result<()> {
        self.heard(text, Instant::now(), self.stops.load(Ordering::Acquire))
    }
    /// `started` is when the sentence began. Words older than a question never answer it.
    fn heard(self: &Arc<Self>, text: &str, started: Instant, stops: u64) -> Result<()> {
        if self.stops.load(Ordering::Acquire) != stops {
            self.emit(0, "ignored", json!({"why":"cancelled before dispatch"}));
            return Ok(());
        }
        let text = text.trim();
        if text.is_empty() {
            return Ok(());
        }
        if self.reviewing() {
            let review = self.reviews.lock().unwrap().clone().ok_or("Review is opening.")?;
            return self.submit_review(review, text, stops).map(|_|());
        }
        match () {
            // Everything they say is typed, so this is the only way out of dictation by voice.
            _ if self.dictating.load(Ordering::Acquire) && control::stop(text) => self.dictate(false),
            _ if self.dictating.load(Ordering::Acquire) => {
                self.host.native(json!({"cmd":"act","verb":"type","text":format!("{text} ")}))?;
            }
            _ => {
                let queued = Instant::now();
                *self.last_said.lock().unwrap() = Some(LastSaid { words: text.into(), at: queued, spoke: None, worked: false });
                let question = self.question.lock().unwrap().as_ref().filter(|q| q.asked < started).map(|q| q.grant);
                self.inbox.send(Inbox::Request(Said { words: text.into(), stops, parent: None, queued, question }))
                    .map_err(|_| "Task scheduler stopped".to_owned())?;
            }
        }
        Ok(())
    }
    /// Gets planner sessions ready for this many tasks. Sends nothing and starts no work.
    pub fn prepare(&self, tasks: usize) {
        self.brain.prepare(tasks);
    }
    fn ask(&self, words: String) {
        let stops = self.stops.load(Ordering::Acquire);
        let _ = self.inbox.send(Inbox::Request(Said { words, stops, parent: None, queued: Instant::now(), question: None }));
    }
    fn pause(&self, on: bool) {
        self.paused.store(on, Ordering::Release);
        if on { self.question.lock().unwrap().take(); }
        self.emit(0, "paused", on);
    }
    fn dictate(&self, on: bool) {
        self.dictating.store(on, Ordering::Release);
        self.emit(0, "dictating", on);
    }
    pub fn approve(&self, grant: u64, allow: bool) -> Result<()> {
        crate::trace::note_for(0, "control", json!({"name":"answer","allow":allow,"grant":grant}));
        let mut question = self.question.lock().unwrap();
        if question.as_ref().is_none_or(|q| q.grant != grant) {
            return Err("That question has closed.".into());
        }
        let _ = question.take().unwrap().reply.try_send(allow);
        Ok(())
    }
    /// They spoke over Flash. Its voice ends, and so does an answer that is only talk. Work goes on.
    fn interrupt(&self) {
        self.hush();
        let talk: Vec<u64> = self.live.lock().unwrap().iter().filter(|t| t.talks()).map(|t| t.id()).collect();
        for id in talk { self.cancel_group(id); }
        self.wake_tasks();
    }
    /// Ends speech only.
    pub fn hush(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
        let _ = self.host.native(json!({"cmd":"silence"}));
        let mut playback = self.playback.lock().unwrap();
        *playback = playback.map(|end| end.min(Instant::now()));
        drop(playback);
        self.end_preview();
    }
    fn wake_tasks(&self) {
        let _ = self.inbox.send(Inbox::Reschedule);
        // Synchronize with the predicate check before either wait releases its lock.
        drop(self.live.lock().unwrap());
        self.changed.notify_all();
        drop(self.hands.lock().unwrap());
        self.handed.notify_all();
    }
    /// Disk setup is included in the full flow. Reserve the handoff before
    /// opening Settings so simultaneous voice turns cannot both present it.
    pub fn request_setup(&self, all: bool) -> (bool, bool) {
        let scope = if all { 2 } else { 1 };
        let previous = self.permission_setup.fetch_max(scope, Ordering::AcqRel);
        (previous < scope, previous == 0)
    }

    /// Ends the work, never the microphone.
    /// `None` ends everything, `Some` one task.
    pub fn stop(&self, task: Option<u64>) {
        crate::trace::note_for(task.unwrap_or(0), "control", json!({"name":"stop","everything":task.is_none()}));
        if let Some(id) = task {
            self.cancel_group(id);
            if let Some(r)=self.reviews.lock().unwrap().as_ref() { r.cancel(Some(id)); }
            self.wake_tasks();
            return;
        }
        self.stops.fetch_add(1, Ordering::AcqRel);
        self.unfinished.lock().unwrap().clear();
        if let Some(r)=self.reviews.lock().unwrap().as_ref() { r.cancel(None); }
        self.question.lock().unwrap().take();
        let revision = {
            let jobs = self.jobs.lock().unwrap();
            for job in jobs.values() {
                job.store(true, Ordering::Release);
            }
            self.next_activity()
        };
        self.hush();
        let _ = self.host.native(json!({"cmd":"halt","revision":revision}));
        self.wake_tasks();
        self.dictate(false);
        let _ = self.host.native(json!({"cmd":"hide","revision":revision}));
    }

    // MARK: Settings

    pub fn warm(self: &Arc<Self>) {
        let app = self.clone();
        thread::spawn(move || {
            let started = Instant::now();
            let result = app.brain.warm();
            let ms = started.elapsed().as_millis() as u64;
            app.emit(0, "brain", json!({"ready":result.is_ok(),"ms":ms,"error":result.err()}));
        });
    }
    pub fn configure(self: &Arc<Self>, model: String, personality: String, autostart: bool) -> Result<bool> {
        let changed = self.brain.configure(&model, &personality)?;
        if let Some(r)=self.reviews.lock().unwrap().clone() { r.configure(&model)?; }
        let first = !self.configured.swap(true, Ordering::AcqRel);
        if first || self.listener.lock().unwrap().is_none() {
            self.listening_wanted.store(autostart, Ordering::Release)
        }
        Ok(first || changed)
    }
    /// Hearing the Mac's own sound is opt-in. Off releases the system audio tap at once.
    pub fn mac_sound(&self, on: bool) -> Result<()> {
        if self.mac_sound.swap(on, Ordering::AcqRel) == on {
            return Ok(());
        }
        let result = self.host.native(json!({"cmd":"room","on":on})).map(|_| ());
        if result.is_err() {
            self.mac_sound.store(false, Ordering::Release);
        }
        if !on {
            self.room.captions.store(false, Ordering::Release);
        }
        result
    }
    fn set_spoken(&self, spoken: bool) {
        if self.spoken.swap(spoken, Ordering::AcqRel) && !spoken { self.hush(); }
    }
    pub fn settings(&self, voice: &str, sensitivity: u64, spoken: bool) -> Result<()> {
        let voice = voice_index(voice).ok_or("Unknown voice")?;
        self.set_spoken(spoken);
        self.voice.store(voice, Ordering::Release);
        self.sensitivity.store(sensitivity.min(100), Ordering::Release);
        Ok(())
    }
    pub fn choose(&self) -> Result<String> {
        let _transition = self.review_lifecycle.lock().unwrap();
        if self.reviewing() { return Err("Close review before changing project.".into()); }
        let path = self.host.native(json!({"cmd":"choose"}))?;
        let path = PathBuf::from(path.as_str().ok_or("No folder chosen")?);
        if !path.is_dir() {
            return Err("Choose a project folder".into());
        }
        std::fs::write(self.root.join("trusted-folder"), path.to_string_lossy().as_bytes())
            .map_err(|e| e.to_string())?;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        *self.project.lock().unwrap() = Some(path);
        Ok(name)
    }
    /// Reads the saved project folder and shows its name.
    pub fn restore(&self) {
        let _transition = self.review_lifecycle.lock().unwrap();
        if self.reviewing() { return; }
        let path = std::fs::read_to_string(self.root.join("trusted-folder"))
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
        let name = path.as_ref().and_then(|p| p.file_name()).unwrap_or_default();
        self.emit(0, "project", name.to_string_lossy());
        *self.project.lock().unwrap() = path;
    }
    pub fn forget(&self) {
        self.close_review();
        *self.project.lock().unwrap() = None;
        let _ = std::fs::remove_file(self.root.join("trusted-folder"));
    }
    pub fn proposals(&self) -> Result<Value> {
        let dir = self.root.join("Proposals");
        if !dir.is_dir() {
            return Err("No proposals yet.".into());
        }
        self.host.native(json!({"cmd":"folder","path":dir}))
    }

    // MARK: Microphone

    pub fn microphone(&self, on: bool) -> Result<()> {
        crate::trace::note_for(0, "control", json!({"name":"microphone","on":on}));
        let _guard = self.capture_lock.lock().unwrap();
        if !on { self.question.lock().unwrap().take(); }
        self.deaf.store(false, Ordering::Release);
        self.listening_wanted.store(on, Ordering::Release);
        self.set_capture(on)
    }
    /// The pill's face. Stops hearing at once, and starts again at once, without closing the
    /// microphone. If the microphone was closed, it opens it.
    pub fn toggle(&self) {
        crate::trace::note_for(0, "control", json!({"name":"pill","was_hearing":self.hearing()}));
        let _guard = self.capture_lock.lock().unwrap();
        self.mic_gen.fetch_add(1, Ordering::AcqRel);
        if self.mic.load(Ordering::Acquire) {
            let deaf = !self.deaf.load(Ordering::Acquire);
            self.deaf.store(deaf, Ordering::Release);
            if deaf {
                self.question.lock().unwrap().take();
                self.emit(0, "partial", "");
            }
            self.emit(0, "mic", !deaf);
            return;
        }
        self.deaf.store(false, Ordering::Release);
        self.listening_wanted.store(true, Ordering::Release);
        if let Err(e) = self.set_capture(true) {
            self.notice(&e)
        }
    }
    /// True while the microphone is open and Flash is hearing it.
    pub fn hearing(&self) -> bool {
        self.mic.load(Ordering::Acquire) && !self.deaf.load(Ordering::Acquire)
    }
    pub fn resume_after_grant(&self) {
        let _guard = self.capture_lock.lock().unwrap();
        if self.listening_wanted.load(Ordering::Acquire) && !self.mic.load(Ordering::Acquire) {
            if let Err(e) = self.set_capture(true) {
                self.notice(&e)
            }
        }
    }
    fn set_capture(&self, on: bool) -> Result<()> {
        if on && self.listener.lock().unwrap().is_none() {
            return Err("Speech recognition is starting.".into());
        }
        self.mic.store(false, Ordering::Release);
        self.mic_gen.fetch_add(1, Ordering::AcqRel);
        let opened = self.host.native(json!({"cmd":"mic","on":on}));
        // While macOS asks for permission, nothing is open and nothing has failed.
        let live = on && opened.as_ref().is_ok_and(|r| r["waiting"] != true);
        let echo = opened.as_ref().is_ok_and(|r| r["echo"] == true);
        self.cancelling.store(live && echo, Ordering::Release);
        if live {
            self.emit(0, "echo", echo);
        }
        self.mic.store(live, Ordering::Release);
        self.emit(0, "mic", live);
        opened.map(|_| ())
    }
    pub fn capture_rebuilt(&self, live: bool, echo: bool) {
        if !self.listening_wanted.load(Ordering::Acquire) { return; }
        self.cancelling.store(live && echo, Ordering::Release);
        let was_live = self.mic.swap(live, Ordering::AcqRel);
        if !live && was_live {
            self.emit(0, "missed", "Microphone disconnected. Retrying.");
        }
        if live {
            self.gap.store(true, Ordering::Release);
            self.emit(0, "echo", echo);
        }
        self.emit(0, "mic", self.hearing());
    }
    pub fn audio(self: &Arc<Self>, x: &[f32], rate: i32) {
        if !x.is_empty() { crate::trace::sound(x, rate); }
        if !x.is_empty() && self.hearing() { self.sounds_in(x, rate); }
        let generation = self.mic_gen.load(Ordering::Acquire);
        if x.is_empty() {
            // Attach the gap to the first subsequent frame, after the queued prefix.
            self.gap.store(true, Ordering::Release);
            return;
        }
        if self.hearing() && (8000..=96000).contains(&rate) {
            if let Ok(tx) = self.listener.try_lock() {
                if let Some(tx) = tx.as_ref() {
                    for samples in x.chunks(512) {
                        let mut frame = Frame {
                            data: [0.; 512],
                            at: Instant::now(),
                            len: samples.len(),
                            rate,
                            generation,
                            stops: self.stops.load(Ordering::Acquire),
                            gap: self.gap.swap(false, Ordering::AcqRel),
                        };
                        frame.data[..frame.len].copy_from_slice(samples);
                        if tx.try_send(frame).is_err() {
                            self.gap.store(true, Ordering::Release);
                            break;
                        }
                    }
                } else {
                    self.gap.store(true, Ordering::Release);
                }
            } else {
                self.gap.store(true, Ordering::Release);
            }
        }
    }
    /// A sharp sound from the microphone: the one being learned, or a learned one, which reaches the
    /// planner as their words `(sound NAME)`. Never while Flash speaks or while they dictate.
    fn sounds_in(self: &Arc<Self>, x: &[f32], rate: i32) {
        let Ok(mut ear) = self.ear.try_lock() else { return };
        let found = ear.hear(x, rate);
        drop(ear);
        if found.is_empty() || self.speaking(Duration::from_millis(150)) || self.dictating.load(Ordering::Acquire) { return; }
        for code in found {
            if let Some(tx) = self.learning.lock().unwrap().take() { let _ = tx.send(code); continue; }
            let known = self.sounds.lock().unwrap();
            let Some(name) = crate::sounds::which(&known, &code).map(str::to_owned) else {
                if !known.is_empty() { self.emit(0, "sound", json!({"heard": code.hex()})); }
                continue;
            };
            drop(known);
            self.emit(0, "sound", json!({"name": name, "heard": code.hex()}));
            let app = self.clone();
            thread::spawn(move || { let _ = app.hear(&format!("(sound {name})")); });
        }
    }
    /// Waits up to `wait` for the next sharp sound and keeps it as NAME. Its code is returned.
    pub fn learn_sound(&self, name: &str, wait: Duration, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let name = name.trim().trim_start_matches('(').trim_end_matches(')').trim();
        if name.is_empty() || name.len() > 40 { return Err("a sound needs a short name".into()); }
        let (tx, rx) = mpsc::channel();
        *self.learning.lock().unwrap() = Some(tx);
        let began = Instant::now();
        let code = loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(code) => break code,
                Err(_) if cancelled() || began.elapsed() > wait => {
                    self.learning.lock().unwrap().take();
                    return Err(format!("heard no sharp sound in {} s", wait.as_secs()));
                }
                Err(_) => {}
            }
        };
        let mut known = self.sounds.lock().unwrap();
        known.push((name.to_string(), code));
        std::fs::write(self.root.join("sounds.txt"), crate::sounds::save(&known)).map_err(|e| e.to_string())?;
        Ok(code.hex())
    }
    pub fn forget_sound(&self, name: &str) -> Result<String> {
        let mut known = self.sounds.lock().unwrap();
        let before = known.len();
        known.retain(|(n, _)| n != name.trim());
        if known.len() == before { return Err(format!("no sound is called {name}")); }
        std::fs::write(self.root.join("sounds.txt"), crate::sounds::save(&known)).map_err(|e| e.to_string())?;
        Ok(format!("forgot the sound {name}"))
    }
    pub fn start_voice(self: &Arc<Self>, role: String) {
        let app = self.clone();
        // Accept the first reply while Phonon is loading.
        let speech = if role == "speak" {
            let mut speaker = self.speaker.lock().unwrap();
            if speaker.is_some() { return; }
            let (tx, rx) = mpsc::sync_channel(64);
            *speaker = Some(tx);
            Some(rx)
        } else { None };
        thread::spawn(move || {
            let result = match role.as_str() {
                "listen" => app.listen(),
                "speak" => app.talk(speech.expect("speaker channel")),
                _ => return,
            };
            if let Err(e) = result {
                if role == "listen" {
                    *app.listener.lock().unwrap() = None;
                    let _ = app.microphone(false);
                }
                if role == "speak" { app.speaker.lock().unwrap().take(); }
                app.emit(0, &role, json!({"error":e}));
            }
        });
    }
}

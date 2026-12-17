//! Flash's state. Hearing and speaking live in `hearing.rs`, the work itself in `agent.rs`.
use crate::{
    assets, brain,
    control::{self, Word},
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
#[path = "pause.rs"]
mod pause;
#[path = "hearing.rs"]
mod hearing;
#[path = "recognition.rs"]
mod recognition;
#[path = "memory.rs"]
mod memory;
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

/// One thing the person said, or a request Flash saved for later.
struct Said {
    words: String,
    stops: u64,
    /// Saved requests wait for the current one. Spoken words change it.
    saved: bool,
}
/// A yes or no Flash is waiting for.
struct Question {
    grant: u64,
    asked: Instant,
    reply: SyncSender<bool>,
}
struct Phrase {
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
}

pub struct Runtime {
    host: Arc<dyn Host>,
    root: PathBuf,
    brain: Arc<brain::Brain>,
    codex: AtomicBool,
    serial: AtomicU64,

    inbox: Sender<Said>,
    stops: AtomicU64,
    /// The requests being worked on now, oldest first.
    live: Mutex<Vec<agent::Live>>,
    /// The task using the mouse and keyboard now, 0 for none.
    hands: Mutex<u64>,
    handed: Condvar,
    /// The task that used them last. Another one brings its own window back first.
    last_hands: AtomicU64,
    question: Mutex<Option<Question>>,
    jobs: Mutex<HashMap<u64, Arc<AtomicBool>>>,
    project: Mutex<Option<PathBuf>>,
    /// Held while the saved reminders are read and written.
    dates: Mutex<()>,

    paused: AtomicBool,
    dictating: AtomicBool,
    configured: AtomicBool,
    listening_wanted: AtomicBool,
    /// Words are arriving right now, so the next step waits for the end of the sentence.
    talking: AtomicBool,
    capture_lock: Mutex<()>,
    mic: AtomicBool,
    /// The pill's pause: the microphone stays open, so listening again is instant, but every
    /// sample is dropped before anything hears it.
    deaf: AtomicBool,
    mic_gen: AtomicU64,
    sensitivity: AtomicU64,
    listener: Mutex<Option<SyncSender<Frame>>>,

    speaker: Mutex<Option<SyncSender<Phrase>>>,
    spoken: AtomicBool,
    voice: AtomicUsize,
    epoch: AtomicU64,
    /// When the speech already queued finishes playing.
    playback: Mutex<Option<Instant>>,
    /// What Flash said lately, to tell its own voice from the person's.
    uttered: Mutex<String>,
    /// What the Mac itself is playing.
    room: room::Room,
}

impl Runtime {
    pub fn new(host: Arc<dyn Host>, root: PathBuf) -> Arc<Self> {
        let (inbox, rx) = mpsc::channel();
        let app = Arc::new(Self {
            host,
            root,
            brain: Arc::default(),
            codex: AtomicBool::new(false),
            serial: AtomicU64::new(1),
            inbox,
            stops: AtomicU64::new(0),
            live: Mutex::default(),
            hands: Mutex::new(0),
            handed: Condvar::new(),
            last_hands: AtomicU64::new(0),
            question: Mutex::default(),
            jobs: Mutex::default(),
            project: Mutex::default(),
            dates: Mutex::default(),
            paused: AtomicBool::new(false),
            dictating: AtomicBool::new(false),
            configured: AtomicBool::new(false),
            listening_wanted: AtomicBool::new(true),
            talking: AtomicBool::new(false),
            capture_lock: Mutex::default(),
            mic: AtomicBool::new(false),
            deaf: AtomicBool::new(false),
            mic_gen: AtomicU64::new(1),
            sensitivity: AtomicU64::new(70),
            listener: Mutex::default(),
            speaker: Mutex::default(),
            spoken: AtomicBool::new(true),
            voice: AtomicUsize::new(0),
            epoch: AtomicU64::new(1),
            playback: Mutex::default(),
            uttered: Mutex::default(),
            room: room::Room::default(),
        });
        let weak = Arc::downgrade(&app);
        thread::spawn(move || agent::work(weak, rx));
        app
    }
    fn id(&self) -> u64 {
        self.serial.fetch_add(1, Ordering::Relaxed)
    }
    fn emit(&self, id: u64, kind: &str, value: impl Serialize) {
        let event = json!({"id":id,"kind":kind,"value":value});
        if matches!(kind, "transcript" | "partial")
            && event["value"].as_str().is_some_and(control::secret)
        {
            return self.host.emit(json!({"id":0,"kind":"partial","value":""}));
        }
        self.host.emit(event)
    }
    fn notice(&self, text: &str) {
        self.emit(0, "notice", text);
        self.speak(0, text)
    }

    // MARK: Words

    pub fn hear(self: &Arc<Self>, text: &str) -> Result<()> {
        self.heard(text, Instant::now())
    }
    /// `started` is when the sentence began. Words older than a question never answer it.
    fn heard(self: &Arc<Self>, text: &str, started: Instant) -> Result<()> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(());
        }
        if control::secret(text) {
            self.notice("Please type passwords and codes yourself. I didn't keep that.");
            return Ok(());
        }
        let word = control::word(text);
        if self.paused.load(Ordering::Acquire)
            && !matches!(word, Some(Word::Resume | Word::Stop | Word::Mute))
        {
            return Ok(());
        }
        if matches!(word, Some(Word::Yes | Word::No)) {
            let mut question = self.question.lock().unwrap();
            if question.as_ref().is_some_and(|q| q.asked < started) {
                let _ = question.take().unwrap().reply.try_send(word == Some(Word::Yes));
                return Ok(());
            }
            if question.is_some() {
                return Ok(());
            }
        }
        match word {
            Some(Word::Stop) => {
                self.stop(None);
                self.emit(0, "notice", "Stopped");
            }
            Some(Word::Hush) => self.hush(),
            Some(Word::Mute) => self.microphone(false)?,
            Some(Word::Pause) => self.pause(true),
            Some(Word::Resume) => self.pause(false),
            Some(Word::EndDictation) => self.dictate(false),
            _ if self.dictating.load(Ordering::Acquire) => {
                self.host.native(json!({"cmd":"act","verb":"type","text":format!("{text} ")}))?;
            }
            _ => self.ask(text.into(), false),
        }
        Ok(())
    }
    fn ask(&self, words: String, saved: bool) {
        let stops = self.stops.load(Ordering::Acquire);
        let _ = self.inbox.send(Said { words, stops, saved });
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
        let mut question = self.question.lock().unwrap();
        if question.as_ref().is_none_or(|q| q.grant != grant) {
            return Err("That question has closed.".into());
        }
        let _ = question.take().unwrap().reply.try_send(allow);
        Ok(())
    }
    /// Ends speech only.
    pub fn hush(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
        let _ = self.host.native(json!({"cmd":"silence"}));
        let mut playback = self.playback.lock().unwrap();
        *playback = playback.map(|end| end.min(Instant::now()));
    }
    /// Ends the work, never the microphone.
    /// `None` ends everything, `Some` one task.
    pub fn stop(&self, task: Option<u64>) {
        if let Some(id) = task {
            if let Some(job) = self.jobs.lock().unwrap().get(&id) {
                job.store(true, Ordering::Release);
            }
            return;
        }
        self.stops.fetch_add(1, Ordering::AcqRel);
        self.question.lock().unwrap().take();
        self.hush();
        let _ = self.host.native(json!({"cmd":"halt"}));
        for job in self.jobs.lock().unwrap().values() {
            job.store(true, Ordering::Release);
        }
        self.dictate(false);
        let _ = self.host.native(json!({"cmd":"hide"}));
    }

    // MARK: Settings

    pub fn warm(self: &Arc<Self>) {
        let app = self.clone();
        thread::spawn(move || {
            let started = Instant::now();
            let result = app.brain.warm();
            app.fallback();
            let ms = started.elapsed().as_millis() as u64;
            app.emit(0, "brain", json!({"ready":result.is_ok(),"ms":ms,"error":result.err()}));
        });
    }
    /// Settings shows which planner answers.
    fn fallback(&self) {
        let codex = self.brain.on_codex();
        if self.codex.swap(codex, Ordering::AcqRel) != codex {
            self.emit(0, "planner_fallback", if codex { brain::CODEX } else { "" });
        }
    }
    pub fn configure(self: &Arc<Self>, model: String, personality: String, autostart: bool) -> Result<()> {
        self.brain.configure(&model, &personality)?;
        if !self.configured.swap(true, Ordering::AcqRel) || self.listener.lock().unwrap().is_none() {
            self.listening_wanted.store(autostart, Ordering::Release)
        }
        Ok(())
    }
    pub fn settings(&self, voice: &str, sensitivity: u64, spoken: bool) -> Result<()> {
        let voice = voice_index(voice).ok_or("Unknown voice")?;
        self.spoken.store(spoken, Ordering::Release);
        self.voice.store(voice, Ordering::Release);
        self.sensitivity.store(sensitivity.min(100), Ordering::Release);
        Ok(())
    }
    pub fn choose(&self) -> Result<String> {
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
        let path = std::fs::read_to_string(self.root.join("trusted-folder"))
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
        let name = path.as_ref().and_then(|p| p.file_name()).unwrap_or_default();
        self.emit(0, "project", name.to_string_lossy());
        *self.project.lock().unwrap() = path;
    }
    pub fn forget(&self) {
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
        let _guard = self.capture_lock.lock().unwrap();
        if !on { self.question.lock().unwrap().take(); }
        self.deaf.store(false, Ordering::Release);
        self.listening_wanted.store(on, Ordering::Release);
        self.set_capture(on)
    }
    /// The pill's face. Stops hearing at once, and starts again at once, without closing the
    /// microphone. If the microphone was closed, it opens it.
    pub fn toggle(&self) {
        let _guard = self.capture_lock.lock().unwrap();
        self.mic_gen.fetch_add(1, Ordering::AcqRel);
        if self.mic.load(Ordering::Acquire) {
            let deaf = !self.deaf.load(Ordering::Acquire);
            self.deaf.store(deaf, Ordering::Release);
            self.talking.store(false, Ordering::Release);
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
        self.talking.store(false, Ordering::Release);
        let opened = self.host.native(json!({"cmd":"mic","on":on}));
        // While macOS asks for permission, nothing is open and nothing has failed.
        let live = on && opened.as_ref().is_ok_and(|r| r["waiting"] != true);
        self.mic.store(live, Ordering::Release);
        self.emit(0, "mic", live);
        opened.map(|_| ())
    }
    pub fn audio(&self, x: &[f32], rate: i32) {
        let generation = self.mic_gen.load(Ordering::Acquire);
        if x.is_empty() {
            // The device dropped a block. Whatever was being said is incomplete.
            self.mic_gen.fetch_add(1, Ordering::AcqRel);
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
                        };
                        frame.data[..frame.len].copy_from_slice(samples);
                        if tx.try_send(frame).is_err() {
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

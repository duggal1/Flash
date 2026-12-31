//! The flight recorder. One folder per session holds everything on one clock: what was heard, the
//! exact message and pictures the planner got, its thinking and reply, every line it wrote with
//! what became of it, every call to the Mac with its answer, when they fell silent and when Flash was
//! heard, every sentence that was never said and why, every setting and button, the load on the Mac,
//! the sounds and the screen. Off unless the person turns it on, and it never leaves this Mac.
//! `scripts/trace.py` reads it.
use crate::{runtime::Host, Result};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{BufWriter, Write},
    os::unix::fs::{DirBuilderExt, FileExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// All recordings together stay under this, and under whatever leaves the disk `SPARE` free, but
/// never shrink below `LEAST`. Recording stops when the disk is down to `DISK_FLOOR`.
const KEEP_BYTES: u64 = 2 << 30;
const SPARE: u64 = 1 << 30;
const LEAST: u64 = 200 << 20;
const DISK_FLOOR: u64 = 300 << 20;
/// Quieter than this for longer than `HUSH` seconds is an empty room. Its place in time stays, its samples do not.
const QUIET: f32 = 0.003;
const HUSH: u64 = 2;
/// How often the load on the Mac is written down.
const LOAD: Duration = Duration::from_secs(5);

static ON: AtomicBool = AtomicBool::new(false);
static REVIEWS: AtomicU64 = AtomicU64::new(0);
/// Review has a separate retention policy. Never duplicate evidence or speech
/// into a general-purpose flight recording, even while the recorder stays on.
pub(crate) struct PrivateReview;
impl PrivateReview {
    pub(crate) fn begin() -> Self {
        REVIEWS.fetch_add(1,Ordering::AcqRel);
        Self
    }
}
impl Drop for PrivateReview {
    fn drop(&mut self) { REVIEWS.fetch_sub(1,Ordering::AcqRel); }
}
static COUNT: AtomicU64 = AtomicU64::new(0);
static TAPE: Mutex<Option<Tape>> = Mutex::new(None);
thread_local! {
    static AT: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
    static THOUGHT: RefCell<String> = const { RefCell::new(String::new()) };
}

#[derive(Clone)]
struct Tape { folder: PathBuf, began: Instant, send: Sender<Note> }
enum Note {
    Line(Value),
    Sound { lane: usize, at: f64, rate: i32, data: Vec<f32> },
    /// Speech queued after this moment was never heard.
    Cut(f64),
    /// This task held a password. It and the words that began it are wiped.
    Private(u64),
    End(Sender<()>),
}

pub fn on() -> bool { ON.load(Ordering::Acquire) }
fn tape() -> Option<Tape> {
    if on() && REVIEWS.load(Ordering::Acquire)==0 { TAPE.lock().unwrap().clone() } else { None }
}
pub fn folder() -> Option<PathBuf> { tape().map(|t| t.folder) }

/// Everything this thread records from now on belongs to this task and reply.
pub fn enter(task: u64, turn: u64) { AT.set((task, turn)); }
pub fn think(text: &str) { if on() && REVIEWS.load(Ordering::Acquire)==0 { THOUGHT.with_borrow_mut(|t| t.push_str(text)); } }
pub fn thought() -> String { THOUGHT.with_borrow_mut(std::mem::take) }

pub fn note(kind: &str, body: Value) { note_as(AT.get().0, kind, body); }
/// For the voice and hearing threads, which serve every task.
pub fn note_for(task: u64, kind: &str, body: Value) { note_as(task, kind, body); }
/// A moment on the recording's clock, in ms.
pub fn clock(at: Instant) -> Option<u64> { tape().map(|t| at.saturating_duration_since(t.began).as_millis() as u64) }
fn note_as(task: u64, kind: &str, mut body: Value) -> u64 {
    let selected = if matches!(kind,"session"|"closed") { TAPE.lock().unwrap().clone() } else { tape() };
    let Some(tape) = selected else { return 0 };
    let n = COUNT.fetch_add(1, Ordering::AcqRel) + 1;
    if !body.is_object() { body = json!({"value": body}); }
    let o = body.as_object_mut().unwrap();
    o.insert("n".into(), json!(n));
    o.insert("ms".into(), json!(tape.began.elapsed().as_millis() as u64));
    o.insert("task".into(), json!(task));
    o.insert("turn".into(), json!(AT.get().1));
    o.insert("kind".into(), json!(kind));
    let _ = tape.send.send(Note::Line(body));
    n
}
/// Saves a picture the planner was sent and gives its name.
pub fn picture(data: &str) -> Option<String> {
    let tape = tape()?;
    let name = format!("pictures/{:05}.jpg", COUNT.fetch_add(1, Ordering::AcqRel) + 1);
    private(&tape.folder.join(&name)).ok()?.write_all(&crate::brain::decode(data)?).ok()?;
    Some(name)
}
pub fn sound(data: &[f32], rate: i32) { hear(0, data, rate) }
/// What the Mac itself plays, when they let Flash hear it.
pub fn played(data: &[f32], rate: i32) { hear(2, data, rate) }
fn hear(lane: usize, data: &[f32], rate: i32) {
    if let Some(tape) = tape() {
        let at = tape.began.elapsed().as_secs_f64() - data.len() as f64 / rate.max(1) as f64;
        let _ = tape.send.send(Note::Sound { lane, at, rate, data: data.to_vec() });
    }
}
pub fn secret(task: u64) { if let Some(tape) = tape() { let _ = tape.send.send(Note::Private(task)); } }
/// Where the planner process writes what goes wrong inside it.
pub fn errors() -> Option<File> { private(&folder()?.join("planner-errors.txt")).ok() }

fn private(path: &Path) -> std::io::Result<File> { OpenOptions::new().create(true).append(true).mode(0o600).open(path) }

fn free(at: &Path) -> u64 {
    Command::new("/bin/df").arg("-k").arg(at).output().ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().nth(1).and_then(|l| l.split_whitespace().nth(3)?.parse::<u64>().ok()))
        .map_or(u64::MAX, |kb| kb.saturating_mul(1024))
}
fn room_left(at: &Path) -> bool { free(at) > DISK_FLOOR }
fn size(folder: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    fs::read_dir(folder).into_iter().flatten().flatten().map(|e| match e.metadata() {
        Ok(m) if m.is_dir() => size(&e.path()),
        Ok(m) => m.blocks() * 512,
        _ => 0,
    }).sum()
}
/// Frees space, oldest first: sounds and pictures of old sessions, then the early sound of this
/// one, then whole old sessions. What happened outlives how it sounded. Only folders this recorder
/// made are ever touched.
fn prune(parent: &Path, now: &Path, lanes: &mut [Option<Wav>]) {
    let mut all: Vec<PathBuf> = fs::read_dir(parent).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("events.jsonl").is_file()).collect();
    all.sort();
    let mut total: u64 = all.iter().map(|p| size(p)).sum();
    let budget = KEEP_BYTES.min(total.saturating_add(free(parent)).saturating_sub(SPARE)).max(LEAST);
    all.retain(|p| p != now);
    for old in &all {
        if total <= budget { return; }
        let before = size(old);
        for name in LANES { let _ = fs::remove_file(old.join(name)); }
        let _ = fs::remove_dir_all(old.join("pictures"));
        total = total.saturating_sub(before.saturating_sub(size(old)));
    }
    if total > budget {
        let before = size(now);
        lanes.iter_mut().flatten().for_each(Wav::forget);
        total = total.saturating_sub(before.saturating_sub(size(now)));
    }
    for old in &all {
        if total <= budget { return; }
        total = total.saturating_sub(size(old));
        let _ = fs::remove_dir_all(old);
    }
}
/// A crash inside Flash leaves its reason beside the events.
fn catch_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |why| {
            // The panicking thread may hold the tape.
            if let Some(tape) = TAPE.try_lock().ok().and_then(|t| t.clone()) {
                if let Ok(mut file) = private(&tape.folder.join("panic.txt")) {
                    let _ = writeln!(file, "{} ms, thread {:?}: {why}\n{}\n", tape.began.elapsed().as_millis(), thread::current().name(), std::backtrace::Backtrace::force_capture());
                }
            }
            before(why);
        }));
    });
}
/// What Flash and its helpers cost, and what else keeps the Mac busy.
fn load() -> Option<Value> {
    let run = |tool: &str, args: &[&str]| Some(String::from_utf8_lossy(&Command::new(tool).args(args).output().ok()?.stdout).into_owned());
    let mut all: Vec<(u32, u32, f64, u64, String)> = run("/bin/ps", &["-Aceo", "pid=,ppid=,pcpu=,rss=,comm="])?.lines().filter_map(|l| {
        let mut w = l.split_whitespace();
        Some((w.next()?.parse().ok()?, w.next()?.parse().ok()?, w.next()?.parse().ok()?, w.next()?.parse().ok()?, w.collect::<Vec<_>>().join(" ")))
    }).collect();
    let mut family = HashSet::from([std::process::id()]);
    while all.iter().any(|p| family.contains(&p.1) && family.insert(p.0)) {}
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    let line = |p: &(u32, u32, f64, u64, String)| json!({"name":p.4,"pid":p.0,"cpu":p.2,"mb":p.3 / 1024});
    let (own, rest): (Vec<_>, Vec<_>) = all.iter().filter(|p| p.4 != "ps").partition(|p| family.contains(&p.0));
    let system = run("/usr/sbin/sysctl", &["-n", "vm.loadavg", "kern.memorystatus_vm_pressure_level", "vm.swapusage"])?;
    let mut system = system.lines().map(str::trim);
    Some(json!({"cpu":own.iter().map(|p| p.2).sum::<f64>().round(),"mb":own.iter().map(|p| p.3 / 1024).sum::<u64>(),"mac_cpu":all.iter().map(|p| p.2).sum::<f64>().round(),
        "flash":own.into_iter().map(line).collect::<Vec<_>>(),"busiest":rest.into_iter().take(3).map(line).collect::<Vec<_>>(),
        "average":system.next(),"memory_pressure":system.next(),"swap":system.next()}))
}

/// Record only pictures already requested by the planner.
pub fn start(folder: PathBuf, about: Value) -> Result<()> {
    stop();
    catch_panics();
    if let Some(parent) = folder.parent() { prune(parent, &folder, &mut []); }
    fs::DirBuilder::new().recursive(true).mode(0o700).create(folder.join("pictures")).map_err(|e| e.to_string())?;
    if !room_left(&folder) { return Err("The disk is almost full, so nothing is recorded.".into()); }
    let events = private(&folder.join("events.jsonl")).map_err(|e| e.to_string())?;
    let (send, notes) = mpsc::channel();
    let here = folder.clone();
    thread::spawn(move || write(here, events, notes));
    let here = folder.clone();
    thread::spawn(move || loop {
        let since = Instant::now();
        while since.elapsed() < LOAD {
            thread::sleep(Duration::from_millis(250));
            if self::folder().as_ref() != Some(&here) { return; }
        }
        if let Some(load) = load() { note_as(0, "load", load); }
    });
    COUNT.store(0, Ordering::Release);
    *TAPE.lock().unwrap() = Some(Tape { folder: folder.clone(), began: Instant::now(), send });
    ON.store(true, Ordering::Release);
    let mut about = about;
    about["started"] = json!(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64);
    about["version"] = json!(env!("CARGO_PKG_VERSION"));
    // Two builds share a version while Flash is being made. This tells them apart.
    about["built"] = json!(std::env::current_exe().and_then(fs::metadata).and_then(|m| m.modified()).ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|t| t.as_millis() as u64));
    note_as(0, "session", about);
    Ok(())
}
pub fn stop() {
    // A recording without this line ended in a crash, or is still running.
    note_as(0, "closed", json!({}));
    ON.store(false, Ordering::Release);
    let Some(tape) = TAPE.lock().unwrap().take() else { return };
    let (done, wait) = mpsc::channel();
    let _ = tape.send.send(Note::End(done));
    let _ = wait.recv_timeout(Duration::from_secs(3));
}

const LANES: [&str; 3] = ["person.wav", "flash.wav", "mac.wav"];
/// Mono 16 bit WAV whose second 0 is the start of the session. Gaps and an empty room take no disk space.
struct Wav { file: File, rate: i32, next: u64, end: u64, headed: Instant, quiet: u64, kept: u64 }
impl Wav {
    fn open(path: &Path, rate: i32) -> Option<Self> {
        let file = OpenOptions::new().create(true).truncate(true).write(true).mode(0o600).open(path).ok()?;
        let mut wav = Self { file, rate, next: 0, end: 0, headed: Instant::now(), quiet: 0, kept: 4096 };
        wav.head();
        Some(wav)
    }
    fn head(&mut self) {
        // Past 4 GB of time the header says as much as it can. The sound itself goes on.
        let (bytes, rate) = ((self.end * 2).min(u32::MAX as u64 - 37) as u32, self.rate as u32);
        let mut h = b"RIFF".to_vec();
        h.extend((36 + bytes).to_le_bytes());
        h.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        h.extend(rate.to_le_bytes());
        h.extend((rate * 2).to_le_bytes());
        h.extend(b"\x02\0\x10\0data");
        h.extend(bytes.to_le_bytes());
        let _ = self.file.write_all_at(&h, 0);
        self.headed = Instant::now();
    }
    fn put(&mut self, at: f64, rate: i32, data: &[f32]) {
        let place = (at.max(0.) * self.rate as f64) as u64;
        // Blocks arrive a little early or late. Only a real gap moves them.
        if place.abs_diff(self.next) > self.rate as u64 / 4 { self.next = place; }
        let count = (data.len() as i64 * self.rate as i64 / rate.max(1) as i64) as usize;
        self.quiet = if data.iter().any(|s| s.abs() > QUIET) { 0 } else { self.quiet + count as u64 };
        if self.quiet > HUSH * self.rate as u64 { self.next += count as u64; return; }
        let bytes: Vec<u8> = (0..count).flat_map(|i| {
            let x = data[(i * data.len() / count.max(1)).min(data.len() - 1)];
            ((x.clamp(-1., 1.) * 32767.) as i16).to_le_bytes()
        }).collect();
        let _ = self.file.write_all_at(&bytes, 44 + self.next * 2);
        self.next += count as u64;
        self.end = self.end.max(self.next);
        if self.headed.elapsed() > Duration::from_secs(2) { self.head(); }
    }
    /// Gives the older half of the sound back to the disk. Every later moment stays where it was.
    fn forget(&mut self) {
        #[repr(C)]
        struct Hole { flags: u32, reserved: u32, offset: i64, length: i64 }
        extern "C" { fn fcntl(fd: i32, command: i32, ...) -> i32; }
        const F_PUNCHHOLE: i32 = 99;
        let length = (self.end * 2).saturating_sub(self.kept) / 2 / 4096 * 4096;
        if length == 0 { return; }
        let hole = Hole { flags: 0, reserved: 0, offset: self.kept as i64, length: length as i64 };
        if unsafe { fcntl(std::os::fd::AsRawFd::as_raw_fd(&self.file), F_PUNCHHOLE, &hole) } == 0 { self.kept += length; }
    }
    fn cut(&mut self, at: f64) {
        let place = (at.max(0.) * self.rate as f64) as u64;
        if place < self.end { self.end = place; self.next = place; let _ = self.file.set_len(44 + place * 2); self.head(); }
    }
    fn wipe(&mut self, from: f64) {
        let from = (from.max(0.) * self.rate as f64) as u64;
        if from < self.end { let _ = self.file.write_all_at(&vec![0; ((self.end - from) * 2) as usize], 44 + from * 2); }
    }
}

fn write(folder: PathBuf, events: File, notes: Receiver<Note>) {
    let (mut checked, mut flushed) = (Instant::now(), Instant::now());
    let mut out = BufWriter::new(events);
    let mut lanes: [Option<Wav>; 3] = [None, None, None];
    let (mut begun, mut hidden) = (HashMap::<u64, u64>::new(), HashSet::<u64>::new());
    loop {
        if checked.elapsed() >= Duration::from_secs(30) {
            checked = Instant::now();
            if let Some(parent) = folder.parent() { prune(parent, &folder, &mut lanes); }
            if !room_left(&folder) {
                let _ = writeln!(out, "{}", json!({"kind":"recorder","task":0,"why":"The disk is almost full, so recording stopped."}));
                let _ = out.flush();
                let mut active = TAPE.lock().unwrap();
                if active.as_ref().is_some_and(|t| t.folder == folder) {
                    ON.store(false, Ordering::Release);
                    active.take();
                }
                lanes.iter_mut().flatten().for_each(Wav::head);
                return;
            }
        }
        // Sound never stops arriving, so the clock decides when events reach the disk, not a pause.
        if flushed.elapsed() >= Duration::from_millis(300) { flushed = Instant::now(); let _ = out.flush(); }
        match notes.recv_timeout(Duration::from_millis(300)) {
            Ok(Note::Line(mut v)) => {
                let task = v["task"].as_u64().unwrap_or(0);
                if v["kind"] == "begin" { begun.insert(task, v["ms"].as_u64().unwrap_or(0)); }
                if hidden.contains(&task) { v = veil(&folder, &v); }
                let _ = writeln!(out, "{v}");
            }
            Ok(Note::Sound { lane, at, rate, data }) if !data.is_empty() => {
                if lanes[lane].is_none() { lanes[lane] = Wav::open(&folder.join(LANES[lane]), rate); }
                if let Some(wav) = &mut lanes[lane] { wav.put(at, rate, &data); }
            }
            Ok(Note::Sound { .. }) => {}
            Ok(Note::Cut(at)) => if let Some(wav) = &mut lanes[1] { wav.cut(at) },
            Ok(Note::Private(task)) => {
                hidden.insert(task);
                let _ = out.flush();
                // The sentence itself came before the task it started.
                let from = begun.get(&task).copied().unwrap_or(0).saturating_sub(10_000);
                let path = folder.join("events.jsonl");
                let kept: String = fs::read_to_string(&path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str::<Value>(l).ok())
                    .map(|v| if v["ms"].as_u64() >= Some(from) && (v["task"] == task || v["task"] == 0 && v["kind"] != "session" && v["kind"] != "load") { veil(&folder, &v) } else { v })
                    .map(|v| format!("{v}\n")).collect();
                if fs::write(&path, kept).is_err() { let _ = fs::remove_file(&path); }
                for wav in lanes.iter_mut().flatten() { wav.wipe(from as f64 / 1000.); }
            }
            Ok(Note::End(done)) => {
                let _ = out.flush();
                lanes.iter_mut().flatten().for_each(Wav::head);
                let _ = done.send(());
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => { let _ = out.flush(); return; }
        }
    }
}
/// Keeps that something happened, and when. Not what.
fn veil(folder: &Path, v: &Value) -> Value {
    let files = v["pictures"].as_array().into_iter().flatten().chain(std::iter::once(&v["file"]));
    for name in files.filter_map(Value::as_str) { let _ = fs::remove_file(folder.join(name)); }
    json!({"n":v["n"],"ms":v["ms"],"task":v["task"],"turn":v["turn"],"kind":v["kind"],"private":true})
}

/// Every event, every call to the Mac and everything spoken passes here on its way.
pub struct Traced(pub Arc<dyn Host>);
impl Host for Traced {
    fn emit(&self, v: Value) {
        if on() && v["kind"] != "level" {
            let (task, kind) = (v["id"].as_u64().unwrap_or(0), v["kind"].as_str().unwrap_or("event"));
            note_as(task, kind, json!({"value": v["value"]}));
        }
        self.0.emit(v)
    }
    fn native(&self, c: Value) -> Result<Value> {
        let Some(tape) = tape() else { return self.0.native(c) };
        let began = Instant::now();
        if c["cmd"] == "silence" { let _ = tape.send.send(Note::Cut(tape.began.elapsed().as_secs_f64())); }
        let result = self.0.native(c.clone());
        let mut body = json!({"cmd":c["cmd"],"in":c,"took":began.elapsed().as_millis() as u64});
        match &result {
            Ok(v) => {
                let mut v = v.clone();
                if let Some(data) = v.get_mut("image").filter(|i| i.is_string()) { *data = json!(format!("picture, {} bytes", data.as_str().unwrap().len() * 3 / 4)); }
                body["out"] = v;
            }
            Err(why) => body["failed"] = json!(why),
        }
        note("mac", body);
        result
    }
    fn pcm(&self, x: &[f32]) -> f64 {
        let left = self.0.pcm(x);
        if let (Some(tape), false) = (tape(), x.is_empty()) {
            if left < 0. { note("mac", json!({"cmd":"speaker","took":0,"failed":"the speaker did not take the sound"})); }
            else { let _ = tape.send.send(Note::Sound { lane: 1, at: tape.began.elapsed().as_secs_f64() + left - x.len() as f64 / 24_000., rate: 24_000, data: x.to_vec() }); }
        }
        left
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Desk;
    impl Host for Desk {
        fn emit(&self, _: Value) {}
        fn native(&self, c: Value) -> Result<Value> { if c["cmd"] == "press" { Err("covered".into()) } else { Ok(json!({"image":"/9j/","sensitive":false})) } }
        fn pcm(&self, x: &[f32]) -> f64 { x.len() as f64 / 24_000. }
    }
    #[test]
    fn one_folder_tells_the_whole_story_and_a_password_is_wiped() {
        let home = std::env::temp_dir().join(format!("flash-trace-{}", std::process::id()));
        let folder = home.join("one");
        start(folder.clone(), json!({})).unwrap();
        let host = Traced(Arc::new(Desk));
        host.emit(json!({"id":1,"kind":"begin","value":{"goal":"save it"}}));
        enter(1, 1);
        let file = picture("/9j/").unwrap();
        note("ask", json!({"text":"New request","pictures":[file]}));
        let _ = host.native(json!({"cmd":"look"}));
        assert!(host.native(json!({"cmd":"press"})).is_err());
        host.pcm(&[0.5; 2400]);
        sound(&[0.5; 1600], 16_000);
        // Another task, in which they say a password.
        host.emit(json!({"id":0,"kind":"transcript","value":"my code is hunter2"}));
        host.emit(json!({"id":2,"kind":"begin","value":{"goal":"my code is hunter2"}}));
        secret(2);
        host.emit(json!({"id":2,"kind":"step","value":"type hunter2"}));
        stop();
        let text = fs::read_to_string(folder.join("events.jsonl")).unwrap();
        let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let of = |kind: &str| lines.iter().filter(|l| l["kind"] == kind).cloned().collect::<Vec<_>>();
        assert_eq!((of("ask")[0]["task"].as_u64(), of("ask")[0]["turn"].as_u64()), (Some(1), Some(1)));
        assert!(of("mac")[0]["out"]["image"].as_str().unwrap().starts_with("picture") && of("mac")[1]["failed"] == "covered");
        assert!(folder.join(of("ask")[0]["pictures"][0].as_str().unwrap()).is_file());
        assert!(!text.contains("hunter2") && text.contains("save it"), "{text}");
        for (name, rate) in [("person.wav", 16_000u32), ("flash.wav", 24_000)] {
            let wav = fs::read(folder.join(name)).unwrap();
            assert_eq!((&wav[..4], u32::from_le_bytes(wav[24..28].try_into().unwrap())), (&b"RIFF"[..], rate));
            assert_eq!(wav.len() - 44, u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize);
        }
        assert!(of("closed").len() == 1 && of("session")[0]["built"].as_u64() > Some(0));
        // Off means nothing is written.
        host.emit(json!({"id":3,"kind":"begin","value":{}}));
        assert_eq!(fs::read_to_string(folder.join("events.jsonl")).unwrap(), text);
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn an_empty_room_costs_nothing_and_old_sound_goes_first() {
        use std::os::unix::fs::MetadataExt;
        let path = std::env::temp_dir().join(format!("flash-quiet-{}.wav", std::process::id()));
        let mut wav = Wav::open(&path, 48_000).unwrap();
        let (voice, room) = (vec![0.5; 4800], vec![0.001; 4800]);
        let mut at = 0.;
        let mut play = |wav: &mut Wav, block: &[f32], seconds: usize| for _ in 0..seconds * 10 { wav.put(at, 48_000, block); at += 0.1; };
        play(&mut wav, &voice, 10);
        play(&mut wav, &room, 600);
        play(&mut wav, &voice, 10);
        wav.head();
        let blocks = |p: &Path| fs::metadata(p).unwrap().blocks() * 512;
        let sound = File::open(&path).unwrap();
        let sample = |second: u64| { let mut b = [0; 2]; sound.read_exact_at(&mut b, 44 + second * 96_000).map(|_| i16::from_le_bytes(b)).unwrap_or(-1) };
        let full = blocks(&path);
        assert!(full < 4_000_000, "ten empty minutes took {full} bytes");
        // What was said after them is still at its own second.
        assert!(sample(5) > 16_000 && sample(300) == 0 && sample(615) > 16_000);
        wav.forget();
        assert!(wav.kept > 4096);
        assert!(sample(5) == 0 && sample(615) > 16_000 && blocks(&path) < full);
        fs::remove_file(path).unwrap();
    }
}

//! The flight recorder. One folder per session holds everything on one clock: what was heard, the
//! exact message and pictures the planner got, its thinking and reply, every line it wrote with
//! what became of it, every call to the Mac with its answer, what was spoken, both sounds and the
//! screen. Off unless the person turns it on, and it never leaves this Mac. `scripts/trace.py` reads it.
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

/// Old sessions go when all of them together pass this. Recording stops when the disk is this full.
const KEEP_BYTES: u64 = 2 << 30;
const DISK_FLOOR_KB: u64 = 300_000;

static ON: AtomicBool = AtomicBool::new(false);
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
fn tape() -> Option<Tape> { if on() { TAPE.lock().unwrap().clone() } else { None } }
pub fn folder() -> Option<PathBuf> { tape().map(|t| t.folder) }

/// Everything this thread records from now on belongs to this task and reply.
pub fn enter(task: u64, turn: u64) { AT.set((task, turn)); }
pub fn think(text: &str) { if on() { THOUGHT.with_borrow_mut(|t| t.push_str(text)); } }
pub fn thought() -> String { THOUGHT.with_borrow_mut(std::mem::take) }

pub fn note(kind: &str, body: Value) { note_as(AT.get().0, kind, body); }
fn note_as(task: u64, kind: &str, mut body: Value) -> u64 {
    let Some(tape) = tape() else { return 0 };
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
pub fn sound(data: &[f32], rate: i32) {
    if let Some(tape) = tape() {
        let at = tape.began.elapsed().as_secs_f64() - data.len() as f64 / rate.max(1) as f64;
        let _ = tape.send.send(Note::Sound { lane: 0, at, rate, data: data.to_vec() });
    }
}
pub fn secret(task: u64) { if let Some(tape) = tape() { let _ = tape.send.send(Note::Private(task)); } }
/// Where the planner process writes what goes wrong inside it.
pub fn errors() -> Option<File> { private(&folder()?.join("planner-errors.txt")).ok() }

fn private(path: &Path) -> std::io::Result<File> { OpenOptions::new().create(true).append(true).mode(0o600).open(path) }

fn room_left(at: &Path) -> bool {
    let free = Command::new("/bin/df").arg("-k").arg(at).output().ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().nth(1).and_then(|l| l.split_whitespace().nth(3)?.parse::<u64>().ok()));
    free.is_none_or(|kb| kb > DISK_FLOOR_KB)
}
fn size(folder: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    fs::read_dir(folder).into_iter().flatten().flatten().map(|e| match e.metadata() {
        Ok(m) if m.is_dir() => size(&e.path()),
        Ok(m) => m.blocks() * 512,
        _ => 0,
    }).sum()
}
/// The oldest sessions leave first. Only folders this recorder made are ever touched.
fn prune(parent: &Path) {
    let mut all: Vec<PathBuf> = fs::read_dir(parent).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("events.jsonl").is_file()).collect();
    all.sort();
    let mut total: u64 = all.iter().map(|p| size(p)).sum();
    for old in all.iter().take(all.len().saturating_sub(1)) {
        if total <= KEEP_BYTES { break; }
        total = total.saturating_sub(size(old));
        let _ = fs::remove_dir_all(old);
    }
}

/// Record only pictures already requested by the planner.
pub fn start(folder: PathBuf, about: Value) -> Result<()> {
    stop();
    if let Some(parent) = folder.parent() { prune(parent); }
    fs::DirBuilder::new().recursive(true).mode(0o700).create(folder.join("pictures")).map_err(|e| e.to_string())?;
    if !room_left(&folder) { return Err("The disk is almost full, so nothing is recorded.".into()); }
    let events = private(&folder.join("events.jsonl")).map_err(|e| e.to_string())?;
    let (send, notes) = mpsc::channel();
    let here = folder.clone();
    thread::spawn(move || write(here, events, notes));
    COUNT.store(0, Ordering::Release);
    *TAPE.lock().unwrap() = Some(Tape { folder: folder.clone(), began: Instant::now(), send });
    ON.store(true, Ordering::Release);
    let mut about = about;
    about["started"] = json!(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64);
    about["version"] = json!(env!("CARGO_PKG_VERSION"));
    note_as(0, "session", about);
    Ok(())
}
pub fn stop() {
    ON.store(false, Ordering::Release);
    let Some(tape) = TAPE.lock().unwrap().take() else { return };
    let (done, wait) = mpsc::channel();
    let _ = tape.send.send(Note::End(done));
    let _ = wait.recv_timeout(Duration::from_secs(3));
}

/// Mono 16 bit WAV whose second 0 is the start of the session. Gaps take no disk space.
struct Wav { file: File, rate: i32, next: u64, end: u64, headed: Instant }
impl Wav {
    fn open(path: &Path, rate: i32) -> Option<Self> {
        let file = OpenOptions::new().create(true).truncate(true).write(true).mode(0o600).open(path).ok()?;
        let mut wav = Self { file, rate, next: 0, end: 0, headed: Instant::now() };
        wav.head();
        Some(wav)
    }
    fn head(&mut self) {
        let (bytes, rate) = ((self.end * 2) as u32, self.rate as u32);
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
        let bytes: Vec<u8> = (0..count).flat_map(|i| {
            let x = data[(i * data.len() / count.max(1)).min(data.len() - 1)];
            ((x.clamp(-1., 1.) * 32767.) as i16).to_le_bytes()
        }).collect();
        let _ = self.file.write_all_at(&bytes, 44 + self.next * 2);
        self.next += count as u64;
        self.end = self.end.max(self.next);
        if self.headed.elapsed() > Duration::from_secs(2) { self.head(); }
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
    let mut checked = Instant::now();
    let mut out = BufWriter::new(events);
    let mut lanes: [Option<Wav>; 2] = [None, None];
    let (mut begun, mut hidden) = (HashMap::<u64, u64>::new(), HashSet::<u64>::new());
    loop {
        if checked.elapsed() >= Duration::from_secs(30) {
            checked = Instant::now();
            if !room_left(&folder) {
                let mut active = TAPE.lock().unwrap();
                if active.as_ref().is_some_and(|t| t.folder == folder) {
                    ON.store(false, Ordering::Release);
                    active.take();
                }
                lanes.iter_mut().flatten().for_each(Wav::head);
                return;
            }
        }
        match notes.recv_timeout(Duration::from_millis(300)) {
            Ok(Note::Line(mut v)) => {
                let task = v["task"].as_u64().unwrap_or(0);
                if v["kind"] == "begin" { begun.insert(task, v["ms"].as_u64().unwrap_or(0)); }
                if hidden.contains(&task) { v = veil(&folder, &v); }
                let _ = writeln!(out, "{v}");
            }
            Ok(Note::Sound { lane, at, rate, data }) if !data.is_empty() => {
                if lanes[lane].is_none() { lanes[lane] = Wav::open(&folder.join(["person.wav", "flash.wav"][lane]), rate); }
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
                    .map(|v| if v["ms"].as_u64() >= Some(from) && (v["task"] == task || v["task"] == 0) { veil(&folder, &v) } else { v })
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
            Err(RecvTimeoutError::Timeout) => { let _ = out.flush(); }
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
        // Off means nothing is written.
        host.emit(json!({"id":3,"kind":"begin","value":{}}));
        assert_eq!(fs::read_to_string(folder.join("events.jsonl")).unwrap(), text);
        fs::remove_dir_all(home).unwrap();
    }
}

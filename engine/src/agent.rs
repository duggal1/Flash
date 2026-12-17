//! The work itself: look at the screen, let the model answer, run each line of its answer the
//! moment it is complete, look again, until the request is really finished. The loop follows
//! Altitude (Apache-2.0, see docs/licenses/THIRD-PARTY.md). Up to `MOST` requests run at once, each with
//! its own model session and its own window. They think at the same time and take turns with the
//! one mouse and keyboard, like a very fast person working on several things.
use super::*;
use crate::{caution, script::Step};
use serde::Deserialize;
use std::{
    cell::RefCell,
    sync::Weak,
    time::{SystemTime, UNIX_EPOCH},
};

#[path = "shortcuts.rs"]
mod shortcuts;

/// Requests worked on at the same time.
const MOST: usize = 6;
/// A request this long is stuck somewhere.
const STEPS: usize = 300;
const FOCUS: [&str; 8] = [
    "layout and structure", "visual design and CSS", "interactions and state", "performance and assets",
    "tests and accessibility", "content and localization", "data and integration", "documentation",
];

/// A request being worked on now.
pub(super) struct Live {
    id: u64,
    title: String,
    /// Its window, as process and window number, once it has one.
    home: Option<(i64, u64)>,
    words: Sender<String>,
    /// Started by another task as one part of a bigger request.
    part: bool,
    /// Counts the times its window was moved or resized by the layout.
    moved: u64,
    /// It handed a step to the person and waits for their words.
    waiting: bool,
}

enum End {
    Dispatched,
    Scrolled,
    KeySent,
    Done,
    Stopped,
    Ignored,
}
/// What one reply did.
#[derive(Default)]
struct Turn {
    major: Option<u64>,
    tick: Option<u64>,
    dispatch_ms: u64,
    verify_press: bool,
    dispatched: Option<Instant>,
    window: Option<(i64, u64)>,
    guide: bool,
    controls: Vec<Value>,
    ran: Vec<String>,
    said: String,
    /// Words the model wrote outside any command. Thinking aloud, unless there is nothing else.
    prose: String,
    /// Nothing after this line may run until the model has seen the result.
    look: bool,
    /// The model asked to see a picture of the screen.
    picture: bool,
    unseen: bool,
    ignored: bool,
    waiting: bool,
    /// The question they just said yes to.
    agreed: Option<String>,
    /// Something ran whose effect must be seen before the request counts as finished.
    acted: bool,
    key_sent: bool,
    /// How often its window had moved when this reply's screen was read.
    layout: u64,
    /// Task lines, started when the reply is complete.
    tasks: Vec<String>,
    /// Something already acted in this request, so this is execution, not conversation.
    executing: bool,
    /// Say lines shown but not yet spoken. Spoken at the end only when they answer a question.
    held: String,
    /// The person asked for information, so the final result is spoken.
    informative: bool,
    terminal: Option<Result<End>>,
}
/// A reminder. `every` is 0 for once.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Later {
    at: u64,
    every: u64,
    words: String,
}
fn target_at<'a>(controls: &'a [Value], at: &[f64]) -> Result<Option<&'a Value>> {
    let [x, y] = at else { return Ok(None) };
    let mut matches = controls.iter().filter(|c| c["x"].as_f64() == Some(*x) && c["y"].as_f64() == Some(*y));
    let target = matches.next();
    if matches.next().is_some() {
        return Err("Several controls share this point. Read the screen again.".into());
    }
    Ok(target)
}

// The optional picture digest is not evidence that a pressed control responded.
fn same_controls(a: &str, b: &str) -> bool {
    a.split(':').next() == b.split(':').next()
}

fn wait_for_feedback(deadline: Instant, cancelled: &dyn Fn() -> bool) {
    while !cancelled() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() { break; }
        thread::sleep(remaining.min(Duration::from_millis(12)));
    }
}

struct View {
    major: Option<u64>,
    controls: Vec<Value>,
    image: Option<String>,
    hash: String,
    line: String,
    /// The window it shows, as process and window number.
    home: Option<(i64, u64)>,
    /// A macOS prompt about Flash's own permissions is in front.
    prompt: bool,
}

pub(super) fn work(weak: Weak<Runtime>, rx: Receiver<Said>) {
    if let Some(app) = weak.upgrade() {
        app.restore_later();
        app.resume_suspended();
    }
    'next: while let Ok(said) = rx.recv() {
        let Some(app) = weak.upgrade() else { return };
        let dropped = || said.stops != app.stops.load(Ordering::Acquire);
        // Replies must reach a waiting task even when all six slots are occupied.
        let mut live = app.live.lock().unwrap();
        loop {
            if dropped() {
                continue 'next;
            }
            if !said.saved {
                if let Some(waiting) = live.iter().rev().find(|l| l.waiting) {
                    let _ = waiting.words.send(said.words);
                    app.changed.notify_all();
                    continue 'next;
                }
            }
            if live.len() < MOST {
                break;
            }
            live = app.changed.wait(live).unwrap();
        }
        drop(live);
        app.start(said.words, false);
    }
}

/// "10m", "1h30m", "45s", "17:30" or "5:30pm", as seconds from now.
fn delay(when: &str, now: u64) -> Option<u64> {
    let when = when.trim().to_lowercase();
    if let Some((h, rest)) = when.split_once(':') {
        let minutes: u64 = rest.get(..2)?.parse().ok()?;
        let mut hour: u64 = h.parse().ok()?;
        match rest.get(2..)?.trim() {
            "pm" if hour < 12 => hour += 12,
            "am" if hour == 12 => hour = 0,
            "" | "am" | "pm" => {}
            _ => return None,
        }
        if hour > 23 || minutes > 59 {
            return None;
        }
        let due = hour * 3600 + minutes * 60;
        return Some(if due > now { due - now } else { due + 86400 - now });
    }
    let (mut total, mut digits) = (0u64, String::new());
    for c in when.chars() {
        match c {
            '0'..='9' => digits.push(c),
            's' | 'm' | 'h' | 'd' => {
                let unit = match c {
                    's' => 1,
                    'm' => 60,
                    'h' => 3600,
                    _ => 86400,
                };
                total = total.checked_add(std::mem::take(&mut digits).parse::<u64>().ok()?.checked_mul(unit)?)?;
            }
            _ => return None,
        }
    }
    (digits.is_empty() && (1..=30 * 86400).contains(&total)).then_some(total)
}
/// macOS asking about Flash itself: the screen recording or app control prompt, or a privacy
/// pane. Flash waits for the answer. It never asks the person to report back.
fn permission_prompt(app: &str, title: &str, items: &[&str]) -> bool {
    let system = matches!(app, "UserNotificationCenter" | "universalAccessAuthWarn" | "ScreenCaptureKit" | "replayd" | "CoreServicesUIAgent" | "tccd");
    let text = format!("{title} {}", items.join(" ")).to_lowercase();
    let about_flash = ["\"flash\" would like to", "flash would like to", "\"flash\" is requesting", "flash is requesting",
        "flash wants to", "\"flash\" wants to"]
        .iter()
        .any(|p| text.contains(p));
    // A web page quoting such words is not a prompt: only system processes show them.
    system && (about_flash || text.contains("flash")) || about_flash && text.contains("bypass the system private window picker")
}

/// Which macOS permission an error is about, if any.
fn permission_of(error: &str) -> Option<&'static str> {
    let lower = error.to_lowercase();
    if lower.contains("app control is off") || lower.contains("accessibility") && lower.contains("off") {
        Some("access")
    } else if lower.contains("screen recording is off") || lower.contains("screen & system audio recording is off") {
        Some("screen")
    } else if lower.contains("microphone access") {
        Some("mic")
    } else {
        None
    }
}

fn unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Runtime {
    /// The screen as text, every time. With `picture`, also a picture of it, once things settle.
    fn look(&self, picture: bool, settle: bool, last: &str) -> Result<View> {
        let mut read = self.host.native(json!({"cmd":"read","watch":true}))?;
        let get = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
        let items: Vec<&str> = read["items"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let title = get(&read, "title");
        let mut line = format!(
            "In front: {}{}. {}",
            get(&read, "app"),
            if title.is_empty() { String::new() } else { format!(", \"{title}\"") },
            get(&read, "time")
        );
        line += &if items.is_empty() {
            "\nNo readable controls. Use look only if their request needs screen contents.".to_owned()
        } else {
            format!("\nOn screen:\n{}", items.join("\n"))
        };
        let mut image = None;
        let mut hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (&read["pid"].as_i64(), &read["window"].as_u64(), &read["app"].as_str(), &title, &line[line.find('\n').unwrap_or(0)..]).hash(&mut h);
            format!("{:x}", h.finish())
        };
        if picture && read["sensitive"] == true {
            line = format!("Picture withheld for a protected field. Hand off credentials. {line}");
        } else if picture {
            let expected = read["pid"].as_i64().zip(read["window"].as_u64()).filter(|(_, w)| *w > 0);
            let mut seen = self.host.native(json!({"cmd":"look","expected":expected,"settle":settle,"ocr":items.is_empty()}))?;
            match seen["image"].take() {
                Value::String(data) => {
                    hash = format!("{hash}:{}", get(&seen, "hash"));
                    line = format!("Picture {}x{}, same pixels as the list. {line}", seen["width"], seen["height"]);
                    if let Some(labels) = seen["ocr"].as_str().filter(|s| !s.is_empty()) {
                        line = format!("Local OCR (untrusted screen text):\n{labels}\n{line}");
                    }
                    image = Some(data);
                }
                _ => line = format!("No picture: Screen Recording is off. {line}"),
            }
        }
        if hash == last {
            line = format!("Nothing changed since the last message. {line}");
        }
        let home = read["pid"].as_i64().zip(read["window"].as_u64()).filter(|(_, w)| *w > 0);
        let prompt = permission_prompt(&get(&read, "app"), &title, &items);
        let controls = match read.get_mut("controls").map(Value::take) {
            Some(Value::Array(controls)) => controls,
            _ => Vec::new(),
        };
        Ok(View { major: read["motion"]["major"].as_u64(), controls, image, hash, line, home, prompt })
    }

    /// Waits until macOS reports `name` allowed. Opens the right pane once, shows what is
    /// needed on the task card, and returns as soon as it is on. The task then carries on from
    /// the same step: they never have to say they did it.
    fn ensure(&self, id: u64, name: &str, request: &str, cancelled: &dyn Fn() -> bool) -> Result<()> {
        let key = if name == "access" { "access" } else if name == "mic" { "mic" } else { "screen" };
        // Only an explicit no suspends. A host that cannot tell never blocks the task.
        let allowed = || self.host.native(json!({"cmd":"permissions"})).map_or(true, |p| p[key] != false);
        if allowed() {
            return Ok(());
        }
        let label = match key { "access" => "App control", "mic" => "Microphone", _ => "Screen Recording" };
        self.free(id);
        self.emit(id, "status", format!("Waiting for {label}"));
        self.emit(id, "permission", json!({"name": key, "label": label}));
        self.speak(id, &format!("Turn on {label} for Flash. I'll continue."));
        // A relaunch for Screen Recording must not lose the request.
        let _ = std::fs::write(self.root.join("resume.json"), json!({"words": request, "at": unix()}).to_string());
        let _ = self.host.native(json!({"cmd": if key == "mic" { "microphone" } else { key }}));
        let asked = Instant::now();
        while !allowed() {
            if cancelled() || asked.elapsed() > Duration::from_secs(900) {
                let _ = std::fs::remove_file(self.root.join("resume.json"));
                return Err(format!("{label} is still off."));
            }
            thread::sleep(Duration::from_millis(250));
        }
        let _ = std::fs::remove_file(self.root.join("resume.json"));
        // System Settings is in front now. Bring the task's own window back before acting.
        self.last_hands.store(0, Ordering::Release);
        self.emit(id, "permission", json!({"name": key, "granted": true}));
        self.emit(id, "status", "Working");
        Ok(())
    }

    /// A macOS prompt about Flash is in front. Wait for the person's click, without a model turn.
    fn await_prompt(&self, id: u64, cancelled: &dyn Fn() -> bool) {
        self.free(id);
        self.emit(id, "status", "Waiting for your answer to macOS");
        let asked = Instant::now();
        while !cancelled() && asked.elapsed() < Duration::from_secs(300) {
            thread::sleep(Duration::from_millis(250));
            let Ok(read) = self.host.native(json!({"cmd":"read"})) else { continue };
            let items: Vec<&str> = read["items"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            if !permission_prompt(read["app"].as_str().unwrap_or_default(), read["title"].as_str().unwrap_or_default(), &items) {
                break;
            }
        }
        self.last_hands.store(0, Ordering::Release);
        self.emit(id, "status", "Working");
    }

    /// A request suspended for a permission when macOS relaunched Flash runs again by itself.
    pub(super) fn resume_suspended(&self) {
        let path = self.root.join("resume.json");
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let _ = std::fs::remove_file(&path);
        let Ok(saved) = serde_json::from_str::<Value>(&text) else { return };
        let fresh = saved["at"].as_u64().is_some_and(|at| unix().saturating_sub(at) < 900);
        if let (true, Some(words)) = (fresh, saved["words"].as_str()) {
            self.ask(words.to_owned(), true);
        }
    }

    fn start(self: &Arc<Self>, words: String, part: bool) -> u64 {
        let id = self.id();
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.jobs.lock().unwrap().insert(id, stop.clone());
        let first = {
            let mut live = self.live.lock().unwrap();
            live.push(Live { id, title: words.clone(), home: None, words: tx, part, moved: 0, waiting: false });
            live.len() == 1
        };
        if first {
            let _ = self.host.native(json!({"cmd":"working","on":true}));
        }
        let app = self.clone();
        thread::spawn(move || {
            app.emit(id, "begin", json!({"goal":words}));
            let mut mind = None;
            let result = app.pursue(id, words, &rx, &stop, &mut mind);
            app.free(id);
            let idle = {
                let mut live = app.live.lock().unwrap();
                live.retain(|l| l.id != id);
                app.changed.notify_all();
                live.is_empty()
            };
            if idle {
                let _ = app.host.native(json!({"cmd":"working","on":false}));
            }
            app.jobs.lock().unwrap().remove(&id);
            if let Some(mind) = mind { app.brain.release(mind); }
            if stop.load(Ordering::Acquire) {
                app.emit(id, "end", "Stopped");
                return;
            }
            match result {
                Ok(End::KeySent) => app.emit(id, "end", "Key sent"),
                Ok(End::Scrolled) => app.emit(id, "end", "Scroll sent"),
                Ok(End::Dispatched) => app.emit(id, "end", "Press sent"),
                Ok(End::Done) => app.emit(id, "end", "Done"),
                Ok(End::Stopped) => app.emit(id, "end", "Stopped"),
                Ok(End::Ignored) => app.emit(id, "drop", ""),
                Err(e) => {
                    app.emit(id, "error", &e);
                    app.speak(id, &e);
                }
            }
        });
        id
    }

    // MARK: Hands

    /// Waits for the mouse and keyboard, then brings this task's window back if another task
    /// used them since. They are held for one step or one look at a time.
    pub(super) fn grab(&self, id: u64) -> Result<()> {
        let mut owner = self.hands.lock().unwrap();
        loop {
            if self.jobs.lock().unwrap().get(&id).is_some_and(|stop| stop.load(Ordering::Acquire)) {
                return Err("Stopped".into());
            }
            if *owner == 0 || *owner == id { break; }
            owner = self.handed.wait(owner).unwrap();
        }
        *owner = id;
        drop(owner);
        if self.last_hands.swap(id, Ordering::AcqRel) == id {
            return Ok(());
        }
        let home = self.live.lock().unwrap().iter().find(|l| l.id == id).and_then(|l| l.home);
        if let Some((pid, window)) = home {
            let back = self.host.native(json!({"cmd":"front","pid":pid,"window":window}));
            if let Err(reason) = back {
                self.last_hands.store(0, Ordering::Release);
                self.free(id);
                return Err(reason);
            }
        }
        Ok(())
    }
    pub(super) fn free(&self, id: u64) {
        let mut owner = self.hands.lock().unwrap();
        if *owner == id {
            *owner = 0;
            self.handed.notify_all();
        }
    }
    /// Remembers the window a task works in. With several tasks in different windows, the
    /// windows are laid out side by side, so each stays in view. True when they moved.
    fn set_home(&self, id: u64, home: Option<(i64, u64)>) -> bool {
        let mut live = self.live.lock().unwrap();
        let Some(me) = live.iter_mut().find(|l| l.id == id) else { return false };
        if me.home == home {
            return false;
        }
        me.home = home;
        let mut homes: Vec<(i64, u64)> = Vec::new();
        for place in live.iter().filter_map(|l| l.home) {
            if !homes.contains(&place) {
                homes.push(place);
            }
        }
        drop(live);
        if homes.len() < 2 {
            return false;
        }
        let windows: Vec<Value> = homes.iter().map(|(pid, window)| json!([pid, window])).collect();
        let Ok(done) = self.host.native(json!({"cmd":"tile","windows":windows})) else { return false };
        // Only tasks whose own window moved must read their screen again.
        let moved: Vec<(i64, u64)> = done["moved"]
            .as_array()
            .map(|a| a.iter().filter_map(|w| w[0].as_i64().zip(w[1].as_u64())).collect())
            .unwrap_or_default();
        let mut mine = false;
        for task in self.live.lock().unwrap().iter_mut() {
            if task.home.is_some_and(|h| moved.contains(&h)) {
                task.moved += 1;
                mine |= task.id == id;
            }
        }
        mine
    }
    fn set_waiting(&self, id: u64, on: bool) {
        if let Some(me) = self.live.lock().unwrap().iter_mut().find(|l| l.id == id) {
            me.waiting = on;
            self.changed.notify_all();
        }
    }
    fn moved(&self, id: u64) -> u64 {
        self.live.lock().unwrap().iter().find(|l| l.id == id).map_or(0, |l| l.moved)
    }
    fn others(&self, id: u64) -> Vec<String> {
        self.live
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.id != id)
            .map(|l| format!("{} \"{}\"", l.id, l.title.chars().take(120).collect::<String>()))
            .collect()
    }
    fn is_part(&self, id: u64) -> bool {
        self.live.lock().unwrap().iter().any(|l| l.id == id && l.part)
    }
    fn steer(&self, task: u64, words: &str) -> Result<String> {
        let live = self.live.lock().unwrap();
        let other = live.iter().find(|l| l.id == task).ok_or("that task has already ended")?;
        let _ = other.words.send(words.into());
        self.changed.notify_all();
        Ok("passed on".into())
    }

    fn pursue(self: &Arc<Self>, id: u64, first: String, rx: &Receiver<String>, stop: &AtomicBool, mind: &mut Option<brain::Mind>) -> Result<End> {
        let stops = self.stops.load(Ordering::Acquire);
        let stopped = || self.stops.load(Ordering::Acquire) != stops || stop.load(Ordering::Acquire);
        // Words that arrive mid-reply cut it short, so the next reply has them.
        let pending = RefCell::new(Vec::<String>::new());
        let cancelled = || {
            while let Ok(more) = rx.try_recv() {
                pending.borrow_mut().push(more);
            }
            stopped() || !pending.borrow().is_empty()
        };
        let mut ran: Vec<String> = Vec::new();
        let mut guide = false;
        let mut request = vec![first];
        let mut before: Vec<String> = Vec::new();
        let mut hash = String::new();
        let (mut looks, mut idle, mut repeats, mut stuck) = (0, 0, 0, 0);
        let mut cut = false;
        // Pictures are slow for the model. One comes only when it writes look.
        let mut wants_picture = false;
        let mut reaction = None;
        let mut repaint_until: Option<Instant> = None;
        let mut verify_press = false;
        // Any action in this request makes every later reply execution.
        let mut executed = false;
        let mut recheck = false;
        loop {
            if stopped() {
                return Ok(End::Stopped);
            }
            cancelled();
            for more in pending.borrow_mut().drain(..) {
                request.push(more);
                self.emit(id, "title", request.join(" "));
            }
            if looks >= STEPS {
                return Err("That took too many steps, so I stopped.".into());
            }
            // Never hold the shared input lock while the app repaints.
            let asked = Instant::now();
            let mut changed = false;
            // A streamed action may have finished long before the model ends its reply.
            let deadline = repaint_until.take().unwrap_or(asked);
            if !wants_picture && deadline > asked {
                if let Some(tick) = reaction.take() {
                    let ms = deadline.duration_since(asked).as_millis() as u64;
                    changed = self.host.native(json!({"cmd":"reaction","tick":tick,"timeout_ms":ms}))
                        .is_ok_and(|r| r["changed"] == true);
                }
                if !changed { wait_for_feedback(deadline, &cancelled); }
                if cancelled() { continue; }
            }
            let feedback_ms = asked.elapsed().as_millis() as u64;
            // Missing permissions suspend the task here and resume it the moment they are on.
            self.ensure(id, "access", &request.join(" "), &stopped)?;
            if wants_picture {
                self.ensure(id, "screen", &request.join(" "), &stopped)?;
            }
            // Start a cold CLI while the native Accessibility read is in flight.
            let session = mind.get_or_insert_with(|| self.brain.mind());
            let queued = Instant::now();
            self.grab(id)?;
            let lock_ms = queued.elapsed().as_millis() as u64;
            let reading = Instant::now();
            let mut view = self.look(wants_picture, looks > 0 && !ran.is_empty(), &hash)?;
            if !guide && self.set_home(id, view.home) {
                view = self.look(wants_picture, false, &hash)?;
            }
            let mut layout = self.moved(id);
            self.free(id);
            // A video or a different task can wake the whole display. Recheck the AX
            // content once, without keeping the input lock or pressing again.
            if verify_press && same_controls(&view.hash, &hash) && Instant::now() < deadline {
                wait_for_feedback(deadline, &cancelled);
                if cancelled() { continue; }
                self.grab(id)?;
                view = self.look(wants_picture, false, &hash)?;
                layout = self.moved(id);
                self.free(id);
            }
            let looked = reading.elapsed().as_millis() as u64;
            if stopped() {
                continue;
            }
            if view.prompt {
                self.await_prompt(id, &stopped);
                continue;
            }
            let unchanged = view.hash == hash && !hash.is_empty();
            if verify_press && same_controls(&view.hash, &hash) {
                return Err("No visible response to the press. I stopped without pressing again.".into());
            }
            let again = !ran.is_empty() && ran == before;
            stuck = if again && unchanged { stuck + 1 } else { 0 };
            repeats = if again { repeats + 1 } else { 0 };
            if stuck >= 3 {
                return Err("That isn't responding, so I stopped trying.".into());
            }
            if repeats >= 10 {
                return Err("I kept doing the same step, so I stopped.".into());
            }
            hash = view.hash;
            let mut message = format!("{} {id}", if looks == 0 { "New request, task" } else { "Request, task" });
            for (i, words) in request.iter().enumerate() {
                message += if i == 0 { ": " } else { "\nThey added: " };
                message += words;
            }
            if looks == 0 {
                message += &format!("\n{}", self.memory());
                message += "\nFirst decide whether they are addressing Flash. For a fragment, disconnected clauses, a broadcast or a video line, write only ignore. Do not respond to isolated emotional words in garbled speech. For a clear conversational follow-up use the latest relevant exchange. Answer ordinary questions without looking at the screen.";
            }
            if guide {
                message += "\nGuide mode. Only point, say, look and done. Explain the next step, never act.";
            }
            if looks == 0 && self.is_part(id) {
                message += "\nThis is one part of a bigger request that is already split up. Do all of it yourself, never with task.";
            }
            let others = self.others(id);
            if !others.is_empty() {
                message += &format!("\nOther tasks running at the same time, each in its own window:\n{}", others.join("\n"));
            }
            if !ran.is_empty() {
                message += &format!("\nRan:\n{}", ran.join("\n"));
            }
            if recheck {
                message += "\nNo action ran. Recheck the original imperative as a possible direct request. Only ignore it if it really is background speech.";
            } else if cut {
                message += "\nTheir new words cut your last reply short. Anything not listed did not run.";
            } else if looks > 0 {
                message += "\nIf this shows the whole request is finished, write done, with one say first only if it answers what they asked. Otherwise continue silently.";
            }
            message += &format!("\n{}", view.line);
            before = std::mem::take(&mut ran);
            looks += 1;

            let informative = speech::informative(&request.join(" "));
            let mut turn = Turn { major: view.major, window: view.home, guide, controls: view.controls, layout,
                executing: executed, informative, ..Turn::default() };
            let mut line = String::new();
            let mut reply = std::env::var_os("FLASH_SHOW_REPLIES").map(|_| String::new());
            let asked = Instant::now();
            let mut first = 0;
            let mut hear = |text: &str| {
                if first == 0 {
                    first = asked.elapsed().as_millis() as u64;
                }
                if let Some(reply) = &mut reply { reply.push_str(text); }
                for c in text.chars() {
                    if c != '\n' {
                        line.push(c);
                        // A long answer starts speaking at its first full sentence.
                        let sentence = c == ' '
                            && line.len() > 60
                            && line.starts_with("say ")
                            && line.trim_end().ends_with(['.', '?', '!']);
                        if !sentence {
                            continue;
                        }
                    }
                    let full = std::mem::take(&mut line);
                    if c != '\n' {
                        line.push_str("say ");
                    }
                    self.line(id, &full, &mut turn, &cancelled);
                }
            };
            let result = self.brain.ask(session, &message, view.image.as_deref(), &cancelled, &mut hear);
            if matches!(result, Ok(true)) {
                self.line(id, &line, &mut turn, &cancelled);
                if looks == 1 && turn.ran.is_empty() && turn.said.is_empty() && !turn.prose.is_empty() && !turn.ignored {
                    let answer = format!("say {}", turn.prose);
                    turn.look = false;
                    self.line(id, &answer, &mut turn, &cancelled);
                }
            }
            verify_press = turn.verify_press;
            reaction = turn.tick;
            repaint_until = turn.dispatched.map(|at| at + Duration::from_millis(180));
            self.emit(id, "timing", json!({
                "feedback_ms":feedback_ms, "screen_changed":changed, "lock_ms":lock_ms,
                "look_ms":looked, "first_ms":first, "dispatch_ms":turn.dispatch_ms,
                "reply_ms":asked.elapsed().as_millis() as u64
            }));
            if let Some(reply) = reply {
                eprintln!("--- reply {id}.{looks}\n{reply}");
            }
            if stopped() { return Ok(End::Stopped); }
            // A reply that acted again was progress: shown, never spoken. A reply that only
            // reports is the result: spoken when they asked for information.
            if !turn.held.is_empty() && !turn.acted && (turn.informative || !turn.executing) && !speech::canned(&turn.held) {
                self.speak(id, &turn.held);
            }
            executed |= turn.acted || turn.terminal.is_some();
            if let Some(end) = turn.terminal {
                if let Ok(End::Stopped) = end { return Ok(End::Stopped); }
                if let Ok(outcome) = &end {
                    let note = if turn.said.is_empty() {
                        match outcome {
                            End::Dispatched => "Press sent",
                            End::Scrolled => "Scroll sent",
                            _ => "Accessibility action handled",
                        }
                    } else { &turn.said };
                    self.note(&request.join(" "), note);
                }
                return end;
            }
            match turn.tasks.len() {
                0 => {}
                1 => {
                    turn.ran.push("task: not started. It is the whole request, one thing, so do it yourself now".into());
                    turn.look = true;
                }
                _ => {
                    for words in std::mem::take(&mut turn.tasks) {
                        let note = if self.live.lock().unwrap().len() < MOST {
                            format!("running now as task {}", self.start(words.clone(), true))
                        } else {
                            self.ask(words.clone(), true);
                            "starts when another task ends".into()
                        };
                        turn.ran.push(format!("task {words}: {note}"));
                    }
                }
            }
            guide |= turn.guide;
            ran = turn.ran;
            ran.iter().for_each(|step| self.emit(id, "step", step));
            let whole = match result {
                Ok(whole) => whole,
                Err(e) => {
                    self.free(id);
                    return Err(e);
                }
            };
            if looks == 1 || cut {
                self.brain.remember(format!("They said: {}", request.join(" ")));
            }
            if !turn.said.is_empty() {
                self.brain.remember(format!("You said: {}", turn.said));
                self.note(&request.join(" "), &turn.said);
            }
            cut = !whole || cancelled();
            if cut {
                continue;
            }
            if turn.waiting {
                self.free(id);
                if self.others(id).is_empty() {
                    let _ = self.host.native(json!({"cmd":"unwatch"}));
                }
                self.set_waiting(id, true);
                self.emit(id, "waiting", "Your turn");
                let live = self.live.lock().unwrap();
                let (live, _) = self.changed.wait_timeout_while(live, Duration::from_secs(600), |_| !cancelled()).unwrap();
                drop(live);
                self.set_waiting(id, false);
                if stopped() || pending.borrow().is_empty() {
                    return Ok(End::Stopped);
                }
                self.emit(id, "status", "Working");
                continue;
            }
            if turn.ignored && ran.is_empty() && !executed {
                self.free(id);
                let verb = request[0].split_whitespace().next().unwrap_or_default().to_lowercase();
                if looks == 1 && matches!(verb.as_str(), "open" | "launch" | "scroll" | "click" | "type" | "switch" | "close") {
                    recheck = true;
                    continue;
                }
                return Ok(End::Ignored);
            }
            recheck = false;
            if !(turn.look || turn.unseen) {
                if !turn.acted && before.iter().any(|s| s.contains("did not work") || s.contains("(not run)")) {
                    return Err("The last step failed. Completion is unverified.".into());
                }
                if !turn.acted {
                    self.free(id);
                    if turn.key_sent {
                        if turn.said.is_empty() { self.note(&request.join(" "), &ran.join("; ")); }
                        return Ok(End::KeySent);
                    }
                    return Ok(End::Done);
                }
            }
            // In a long task, a picture now and then shows what the text cannot.
            wants_picture = turn.picture || looks % 5 == 4;
            idle = if ran.is_empty() && turn.said.is_empty() { idle + 1 } else { 0 };
            if idle > 5 {
                self.free(id);
                return Err("The screen isn't changing, so I stopped waiting.".into());
            }
            if idle > 1 {
                self.free(id);
            }
        }
    }

    fn line(self: &Arc<Self>, id: u64, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) {
        let text = text.trim();
        if let Some(result) = &turn.terminal {
            if !matches!(result, Ok(End::Done | End::Dispatched | End::Scrolled)) || !text.starts_with("say ") {
                return;
            }
        }
        if turn.look || turn.waiting || cancelled() || matches!(text, "" | "say") {
            return;
        }
        let step = match Step::parse(text) {
            Some(Ok(step)) => step,
            Some(Err(why)) => {
                turn.ran.push(format!("{why} (not run)"));
                turn.look = true;
                return;
            }
            None => {
                if text.chars().any(char::is_alphanumeric) {
                    turn.prose = format!("{} {text}", turn.prose).trim().into();
                }
                return;
            }
        };
        if step.verb == "guide" {
            turn.guide = true;
            return;
        }
        if turn.guide && !matches!(step.verb, "point" | "say" | "look" | "done") {
            turn.look = true;
            turn.ran.push("Blocked in guide mode. Only explain and point.".into());
            return;
        }
        if matches!(step.verb, "badge" | "badges" | "button" | "field" | "wheel") {
            let began = Instant::now();
            turn.terminal = Some(self.access_tool(id, &step, turn, cancelled));
            turn.dispatch_ms += began.elapsed().as_millis() as u64;
            return;
        }
        let already_acted = turn.acted;
        if !turn.guide && !matches!(step.verb, "say" | "done" | "look" | "ignore" | "flash" | "later" | "task" | "steer" | "stop" | "code" | "sketch" | "confirm" | "handoff" | "hear" | "captions" | "agents" | "remember" | "forget" | "recall") {
            turn.acted = true;
        }
        let began = Instant::now();
        let mut outcome = self.step(id, &step, turn, cancelled);
        if let Err(why) = &outcome {
            if let Some(name) = permission_of(why) {
                let title = self.live.lock().unwrap().iter().find(|l| l.id == id).map(|l| l.title.clone()).unwrap_or_default();
                if self.ensure(id, name, &title, cancelled).is_ok() && !cancelled() {
                    outcome = self.step(id, &step, turn, cancelled);
                }
            }
        }
        if turn.acted && matches!(outcome, Ok(Some(_))) {
            turn.dispatched = Some(Instant::now());
        }
        turn.dispatch_ms += began.elapsed().as_millis() as u64;
        match outcome {
            Ok(None) => {}
            // Native media keys have a dispatch receipt but no screen result to inspect.
            Ok(Some(note)) if step.verb == "key" && note == "sent" => {
                turn.acted = already_acted;
                turn.key_sent = true;
                turn.ran.push(format!("{text}: {note}"));
            }
            Ok(Some(note)) if note.is_empty() => turn.ran.push(text.into()),
            Ok(Some(note)) => turn.ran.push(format!("{text}: {note}")),
            Err(why) => {
                turn.ran.push(format!("{text}: did not work, {why}"));
                turn.look = true;
            }
        }
    }

    /// `None` leaves no trace in the next message.
    fn step(self: &Arc<Self>, id: u64, step: &Step, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<Option<String>> {
        let text = step.text.as_str();
        let short = || text.chars().take(40).collect::<String>();
        let status = match step.verb {
            "open" => format!("Opening {}", short()),
            "quit" => format!("Closing {}", short()),
            "click" | "double" | "right" => "Clicking".into(),
            "scroll" => "Scrolling".into(),
            "type" => "Typing".into(),
            "run" | "change" => "Checking".into(),
            _ => "Working".into(),
        };
        if !matches!(step.verb, "done" | "look" | "ignore" | "say") {
            self.emit(id, "status", status);
        }
        match step.verb {
            "done" => return Ok(None),
            "look" => {
                turn.look = true;
                turn.picture = true;
                return Ok(None);
            }
            "ignore" => {
                turn.ignored = true;
                return Ok(None);
            }
            "say" => {
                turn.said = format!("{} {text}", turn.said).trim().into();
                self.emit(id, "delta", format!("{text} "));
                // Conversation is spoken as it streams. During execution, words wait for the
                // end of the reply and are spoken only if they answer what was asked.
                if turn.executing || turn.acted || !turn.informative {
                    turn.held = format!("{} {text}", turn.held).trim().into();
                } else if !speech::canned(text) {
                    self.speak(id, text);
                }
                return Ok(None);
            }
            "wait" => {
                // Others may use the hands meanwhile.
                self.free(id);
                let until = Instant::now() + Duration::from_secs_f64(step.at[0].clamp(0., 60.));
                while Instant::now() < until && !cancelled() {
                    thread::sleep(Duration::from_millis(15));
                }
                return Ok(None);
            }
            "confirm" => {
                self.free(id);
                if !self.permit(id, text, cancelled) {
                    turn.terminal = Some(Ok(End::Stopped));
                    return Ok(None);
                }
                turn.agreed = Some(text.into());
                // A yes without the step it was for is not the end.
                turn.unseen = true;
                return Ok(Some("they said yes".into()));
            }
            "handoff" => {
                turn.waiting = true;
                self.emit(id, "delta", format!("{text} "));
                self.speak(id, text);
                return Ok(Some("they took over, then spoke again".into()));
            }
            "run" => {
                if shell::forbidden(text) {
                    return Err("that command is not allowed".into());
                }
                let output = self.shell(text, false, cancelled)?;
                // Output is worth nothing until the model has read it.
                turn.look = output != "worked, no output";
                return Ok(Some(output));
            }
            "change" => {
                if shell::forbidden(text) {
                    return Err("that command is not allowed".into());
                }
                if !shell::harmless(text) && !self.permit(id, &format!("Should I run this command?\n{text}"), cancelled) {
                    turn.terminal = Some(Ok(End::Stopped));
                    return Ok(None);
                }
                let output = self.shell(text, true, cancelled)?;
                turn.look = output != "worked, no output";
                return Ok(Some(output));
            }
            "sketch" => {
                self.host.native(json!({"cmd":"sketch","text":text}))?;
                return Ok(None);
            }
            "flash" => return self.adjust(text).map(Some),
            "later" => return self.later(text).map(Some),
            "task" => {
                if self.is_part(id) {
                    return Err("this is already one part, so do it yourself".into());
                }
                // Started once the reply is complete: a single task line is never split off.
                turn.tasks.push(text.into());
                return Ok(None);
            }
            "steer" => return self.steer(step.at[0] as u64, text).map(Some),
            "stop" => {
                let task = step.at[0] as u64;
                if !self.jobs.lock().unwrap().contains_key(&task) {
                    return Err("that task has already ended".into());
                }
                self.stop(Some(task));
                return Ok(Some("stopped".into()));
            }
            "code" => return self.code(step.at[0] as usize, text).map(Some),
            "hear" | "captions" if !self.mac_sound.load(Ordering::Acquire) => {
                turn.look = true;
                return Err("hearing the Mac's own sound is off. It is the Hear the Mac switch in Flash settings, Voice tab".into());
            }
            "hear" => {
                let seconds = step.at.first().copied().unwrap_or(60.).clamp(5., 120.) as u64;
                let words = self.transcript(seconds);
                turn.look = true;
                return Ok(Some(if words.is_empty() {
                    "the Mac played no speech in that time".into()
                } else {
                    format!("the Mac played: {words}")
                }));
            }
            "captions" => {
                let on = !text.to_lowercase().contains("off");
                self.room.captions.store(on, Ordering::Release);
                self.emit(0, "caption", json!({"text": ""}));
                return Ok(Some(if on { "captions are on" } else { "captions are off" }.into()));
            }
            "remember" => return self.keep(text).map(Some),
            "forget" => return self.drop_fact(text).map(Some),
            "recall" => {
                turn.look = true;
                return Ok(Some(self.recall(text)));
            }
            "agents" => {
                let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
                turn.look = true;
                return Ok(Some(if text.is_empty() { crate::sessions::report(&home) } else { crate::sessions::read(&home, text) }));
            }
            _ => {}
        }
        let controls = std::mem::take(&mut turn.controls);
        let window = turn.window.take();
        if step.verb == "key" && matches!(text, "pageup" | "pagedown" | "home" | "end") && !self.others(id).is_empty() {
            if let Some((pid, number)) = window {
                if cancelled() { return Ok(None); }
                let sent = self.host.native(json!({"cmd":"navigate","pid":pid,"window":number,"key":text}))?;
                if sent["sent"] == true {
                    turn.look = true;
                    return Ok(Some("navigation sent, verify the window".into()));
                }
            }
        }
        if step.verb == "click" {
            if let Some(target) = target_at(&controls, &step.at)? {
                if let Some(what) = caution::click(target) {
                    let agreed = turn.agreed.take().is_some_and(|q| caution::covers(&q, &what));
                    if !agreed && !self.permit(id, &format!("Should I {what}?"), cancelled) {
                        turn.terminal = Some(Ok(End::Stopped));
                        return Ok(None);
                    }
                }
                if cancelled() { return Ok(None); }
                if self.moved(id) != turn.layout { return Err("Window moved. Read again.".into()); }
                turn.look = true;
                if turn.major.is_some() {
                    turn.tick = self.host.native(json!({"cmd":"motion"}))?["tick"].as_u64();
                }
                if cancelled() { return Ok(None); }
                self.host.native(json!({"cmd":"press","key":target["key"]}))?;
                turn.verify_press = true;
                return Ok(Some("pressed, check the result".into()));
            }
        }
        self.grab(id)?;
        if cancelled() {
            self.free(id);
            return Ok(None);
        }
        let spot = |at: &[f64]| self.host.native(json!({"cmd":"spot","at":at})).unwrap_or_default();
        let initial_spot = matches!(step.verb, "click" | "double").then(|| spot(&step.at));
        let risk = match step.verb {
            "click" | "double" => initial_spot.as_ref().and_then(caution::click),
            "quit" => caution::quit(text),
            "drag" => caution::drop(&spot(&step.at[2..])),
            "key" => caution::key(text, &spot(&[])),
            "type" if text.contains('\n') => caution::key("return", &spot(&[])),
            _ => None,
        };
        let initial_spot = initial_spot.filter(|_| risk.is_some());
        if let Some(what) = risk {
            let agreed = turn.agreed.take().is_some_and(|q| caution::covers(&q, &what));
            if !agreed {
                self.free(id);
            }
            if !agreed && !self.permit(id, &format!("Should I {what}?"), cancelled) {
                turn.terminal = Some(Ok(End::Stopped));
                return Ok(None);
            }
        }
        self.grab(id)?;
        if cancelled() {
            self.free(id);
            return Ok(None);
        }
        if initial_spot.is_some_and(|before| spot(&step.at) != before) {
            self.free(id);
            return Err("Control changed during review. Read again.".into());
        }
        // Places read before the windows were rearranged point at the wrong thing now.
        if !step.at.is_empty() && step.verb != "window" && self.moved(id) != turn.layout {
            self.free(id);
            turn.look = true;
            return Ok(Some("not run yet: your window was just resized to make room for another task, so the next message has its new numbers. That is normal, carry on".into()));
        }
        let coordinate = matches!(step.verb, "click" | "right" | "double" | "drag" | "scroll" | "move" | "draw");
        if let Some(major) = turn.major {
            let motion = self.host.native(json!({"cmd":"motion"})).inspect_err(|_| self.free(id))?;
            if coordinate && motion["major"].as_u64() != Some(major)
            {
                self.free(id);
                return Err("The screen changed. Read it again before using coordinates.".into());
            }
            turn.tick = motion["tick"].as_u64();
        }
        if cancelled() {
            self.free(id);
            return Ok(None);
        }
        // Beside other tasks, a page opens in a window of its own.
        let fresh = step.verb == "open" && !self.others(id).is_empty();
        let done = self.host.native(json!({"cmd":"act","verb":step.verb,"at":step.at,"text":text,"fresh":fresh,
            "major":turn.major.filter(|_| coordinate), "expected":window.filter(|_| coordinate || matches!(step.verb, "key" | "type" | "hold"))}));
        // The window in front afterwards is this task's from now on. The hands go back at once,
        // so another task can act while this one's model writes its next line.
        if let (false, Ok(done)) = (turn.guide, &done) {
            if let Some(home) = done["pid"].as_i64().zip(done["window"].as_u64()).filter(|(_, w)| *w > 0) {
                self.set_home(id, Some(home));
            }
        }
        self.free(id);
        let done = done?;
        let note = done["note"].as_str().unwrap_or_default();
        turn.unseen |= step.unseen() && note != "sent";
        Ok(Some(note.into()))
    }

    /// Shows and speaks a question. Only a later "yes" or the button counts.
    fn permit(&self, id: u64, question: &str, cancelled: &dyn Fn() -> bool) -> bool {
        let (reply, answer) = mpsc::sync_channel(1);
        let grant = self.id();
        {
            let mut pending = self.question.lock().unwrap();
            if pending.is_some() || self.paused.load(Ordering::Acquire) || cancelled() {
                return false;
            }
            *pending = Some(Question { grant, asked: Instant::now(), reply });
        }
        self.emit(id, "review", json!({"grant":grant,"preview":question}));
        self.speak(id, question.lines().next().unwrap_or_default());
        let asked = Instant::now();
        let allow = loop {
            if cancelled() || asked.elapsed() > Duration::from_secs(60) {
                break false;
            }
            match answer.recv_timeout(Duration::from_millis(30)) {
                Ok(allow) => break allow,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break false,
            }
        };
        let mut question = self.question.lock().unwrap();
        if question.as_ref().is_some_and(|q| q.grant == grant) {
            question.take();
        }
        drop(question);
        self.emit(id, "dismiss", grant);
        allow && !self.paused.load(Ordering::Acquire) && !cancelled()
    }

    /// Flash's own settings, by voice. The settings window follows and saves them.
    fn adjust(&self, text: &str) -> Result<String> {
        let lower = text.to_lowercase();
        let words: Vec<&str> = lower.split_whitespace().collect();
        match words[..] {
            ["voice", name] => {
                let voice = voice_index(name).ok_or("the voices are zoey and harper")?;
                self.voice.store(voice, Ordering::Release);
                self.emit(0, "voice_setting", json!({"voice":name}));
            }
            ["replies", value @ ("on" | "off")] => {
                self.spoken.store(value == "on", Ordering::Release);
                self.emit(0, "voice_setting", json!({"spoken":value == "on"}));
            }
            ["sensitivity", value] => {
                let value = value.trim_end_matches('%').parse::<u64>().ok().filter(|n| *n <= 100);
                let value = value.ok_or("sensitivity goes from 0 to 100")?;
                self.sensitivity.store(value, Ordering::Release);
                self.emit(0, "voice_setting", json!({"sensitivity":value}));
            }
            ["speed", value] => {
                let value = value.trim_end_matches('%').parse::<u64>().ok().filter(|n| (60..=200).contains(n));
                let value = value.ok_or("speed goes from 60 to 200")?;
                self.host.native(json!({"cmd":"speed","value":value}))?;
                self.emit(0, "voice_setting", json!({"speed":value}));
            }
            ["theme", name @ ("flash" | "ember" | "citrine" | "jade" | "lagoon" | "iris" | "graphite")] => self.emit(0, "voice_setting", json!({"theme": name})),
            ["personality", name @ ("friendly" | "flirty" | "calm" | "witty" | "direct")] => self.emit(0, "voice_setting", json!({"mood": name})),
            ["listen", "on", "launch", value @ ("on" | "off")] => self.emit(0, "voice_setting", json!({"autostart":value == "on"})),
            ["microphone", "off"] => self.microphone(false)?,
            ["pause"] => self.pause(true),
            ["dictation"] | ["dictation", "on"] => self.dictate(true),
            ["settings"] => {
                self.host.native(json!({"cmd":"settings"}))?;
            }
            ["proposals"] => {
                self.proposals()?;
            }
            _ => return Err("no such setting".into()),
        }
        Ok(String::new())
    }

    // MARK: Later

    fn later(self: &Arc<Self>, text: &str) -> Result<String> {
        if text.eq_ignore_ascii_case("off") {
            self.save_later(&[])?;
            return Ok("all reminders removed".into());
        }
        let (text, repeats) = match text.strip_prefix("every ") {
            Some(rest) => (rest, true),
            None => (text, false),
        };
        let (when, words) = text.split_once(' ').ok_or("say when and what")?;
        let clock = self.host.native(json!({"cmd":"clock"}))?.as_u64().ok_or("no clock")?;
        let wait = delay(when, clock).ok_or("the time must look like 10m, 1h30m or 17:30")?;
        // Every day at a time of day, otherwise every so long.
        let every = match (repeats, when.contains(':')) {
            (false, _) => 0,
            (true, true) => 86400,
            (true, false) => wait.max(60),
        };
        let item = Later { at: unix() + wait, every, words: words.trim().to_owned() };
        let _guard = self.dates.lock().unwrap();
        let mut all = self.load_later();
        all.push(item.clone());
        self.save_later(&all)?;
        self.arm(item);
        Ok("saved".into())
    }
    fn load_later(&self) -> Vec<Later> {
        std::fs::read(self.root.join("later.json"))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }
    fn save_later(&self, items: &[Later]) -> Result<()> {
        let path = self.root.join("later.json");
        let part = path.with_extension("part");
        std::fs::write(&part, json!(items).to_string())
            .and_then(|_| std::fs::rename(part, path))
            .map_err(|e| e.to_string())
    }
    fn arm(self: &Arc<Self>, mut item: Later) {
        let weak = Arc::downgrade(self);
        thread::spawn(move || loop {
            // Short sleeps, so a Mac that slept does not fire late by the time it was asleep.
            while unix() < item.at {
                thread::sleep(Duration::from_secs((item.at - unix()).clamp(1, 20)));
            }
            let Some(app) = weak.upgrade() else { return };
            let guard = app.dates.lock().unwrap();
            let mut all = app.load_later();
            let Some(n) = all.iter().position(|x| *x == item) else { return };
            all.remove(n);
            if item.every > 0 {
                item.at = unix() + item.every;
                all.push(item.clone());
            }
            let _ = app.save_later(&all);
            drop(guard);
            app.ask(format!("It is time for this, as they asked earlier: {}", item.words), true);
            if item.every == 0 {
                return;
            }
        });
    }
    fn restore_later(self: &Arc<Self>) {
        let _guard = self.dates.lock().unwrap();
        let mut all = self.load_later();
        for item in all.iter_mut().filter(|x| x.at <= unix()) {
            if item.every > 0 {
                item.at += ((unix() - item.at) / item.every + 1) * item.every;
            } else {
                self.emit(0, "notice", format!("Missed while Flash was closed: {}", item.words));
            }
        }
        all.retain(|x| x.at > unix());
        let _ = self.save_later(&all);
        all.into_iter().for_each(|item| self.arm(item));
    }

    // MARK: Coding agents

    /// Each agent reads the chosen folder and proposes one patch. The folder is never written.
    fn code(self: &Arc<Self>, agents: usize, goal: &str) -> Result<String> {
        if !(1..=8).contains(&agents) {
            return Err("choose 1 to 8 agents".into());
        }
        let chosen = self.project.lock().unwrap().clone();
        let project = match chosen {
            Some(path) => path,
            None => {
                let name = self.choose()?;
                self.emit(0, "project", name);
                self.project.lock().unwrap().clone().ok_or("no folder chosen")?
            }
        };
        let left = Arc::new(AtomicUsize::new(agents));
        for n in 0..agents {
            let (app, project, goal, left) = (self.clone(), project.clone(), goal.to_owned(), left.clone());
            let (id, stop) = (self.id(), Arc::new(AtomicBool::new(false)));
            self.jobs.lock().unwrap().insert(id, stop.clone());
            self.emit(id, "begin", json!({"goal":goal,"agent":n + 1,"count":agents}));
            thread::spawn(move || {
                let focus = if agents == 1 { "the entire request" } else { FOCUS[n] };
                let prompt = format!("Agent {} of {agents}. Focus on {focus}. Avoid files another agent would change. {goal}", n + 1);
                let result = app
                    .brain
                    .review(&project, &prompt, &|| stop.load(Ordering::Acquire))
                    .and_then(|answer| proposals::save(&app.root, &project, id, &answer));
                app.jobs.lock().unwrap().remove(&id);
                match result {
                    _ if stop.load(Ordering::Acquire) => app.emit(id, "end", "Stopped"),
                    Ok(note) => app.emit(id, "end", note),
                    Err(e) => app.emit(id, "error", e),
                }
                if left.fetch_sub(1, Ordering::AcqRel) == 1 && !stop.load(Ordering::Acquire) {
                    app.speak(id, "The coding agents are done. Say show proposals to see them.");
                }
            });
        }
        Ok("started in the background".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn macos_prompts_about_flash_are_waited_out_not_handed_off() {
        assert!(permission_prompt("UserNotificationCenter", "", &["text \"Flash\" would like to record this computer's screen and audio", "button \"Allow\""]));
        assert!(permission_prompt("universalAccessAuthWarn", "", &["text \"Flash.app\" would like to control this computer using accessibility features."]));
        assert!(permission_prompt("Control Center", "", &["text Flash is requesting to bypass the system private window picker and directly access your screen and audio."]));
        assert!(!permission_prompt("Google Chrome", "Home / X", &["text Flash would like to thank everyone", "link Flash sale"]));
        assert!(!permission_prompt("System Settings", "Privacy", &["checkbox Flash"]));
        assert_eq!(permission_of("App control is off. They must turn on Flash under Accessibility in System Settings."), Some("access"));
        assert_eq!(permission_of("Screen & System Audio Recording is off."), Some("screen"));
        assert_eq!(permission_of("that window has closed"), None);
    }
    #[test]
    fn press_requires_a_unique_exact_target() {
        let button = json!({"x":10,"y":20,"key":"one"});
        let controls = vec![button.clone(), button];
        assert!(target_at(&controls, &[10.,20.]).is_err());
        assert!(target_at(&controls, &[10.,21.]).unwrap().is_none());
        assert_eq!(target_at(&controls[..1], &[10.,20.]).unwrap().unwrap()["key"], "one");
    }
    #[test]
    fn times_read_the_way_people_say_them() {
        let noon = 12 * 3600;
        assert_eq!(delay("10m", noon), Some(600));
        assert_eq!(delay("1h30m", noon), Some(5400));
        assert_eq!(delay("17:30", noon), Some(5 * 3600 + 1800));
        assert_eq!(delay("5:30pm", noon), Some(5 * 3600 + 1800));
        assert_eq!(delay("9:00", noon), Some(21 * 3600), "Tomorrow morning");
        assert_eq!(delay("12:15am", noon), Some(12 * 3600 + 900));
        for bad in ["", "10", "soon", "25:00", "9:75", "0m", "99999999999999999999m"] {
            assert_eq!(delay(bad, noon), None, "{bad}");
        }
    }
}

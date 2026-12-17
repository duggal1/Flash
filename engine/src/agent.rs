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
    /// The first reply to their words. The rest of their sentence may still change it.
    first: bool,
    /// How often its window had moved when this reply's screen was read.
    layout: u64,
    /// Task lines, started when the reply is complete.
    tasks: Vec<String>,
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
}

pub(super) fn work(weak: Weak<Runtime>, rx: Receiver<Said>) {
    if let Some(app) = weak.upgrade() {
        app.restore_later();
    }
    'next: while let Ok(said) = rx.recv() {
        let Some(app) = weak.upgrade() else { return };
        let dropped = || said.stops != app.stops.load(Ordering::Acquire) && !said.saved;
        // Past `MOST`, a request waits for a place. A stop meanwhile drops it.
        while app.live.lock().unwrap().len() >= MOST {
            if dropped() {
                continue 'next;
            }
            thread::sleep(Duration::from_millis(40));
        }
        if !dropped() {
            app.start(said.words, false);
        }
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
        let controls = match read.get_mut("controls").map(Value::take) {
            Some(Value::Array(controls)) => controls,
            _ => Vec::new(),
        };
        Ok(View { major: read["motion"]["major"].as_u64(), controls, image, hash, line, home })
    }

    fn start(self: &Arc<Self>, words: String, part: bool) -> u64 {
        let id = self.id();
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.jobs.lock().unwrap().insert(id, stop.clone());
        let first = {
            let mut live = self.live.lock().unwrap();
            live.push(Live { id, title: words.clone(), home: None, words: tx, part, moved: 0 });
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
                live.is_empty()
            };
            if idle {
                let _ = app.host.native(json!({"cmd":"working","on":false}));
            }
            app.jobs.lock().unwrap().remove(&id);
            if let Some(mind) = mind { app.brain.release(mind); }
            app.fallback();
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
    fn grab(&self, id: u64) -> Result<()> {
        let mut owner = self.hands.lock().unwrap();
        while *owner != 0 && *owner != id {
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
    fn free(&self, id: u64) {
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
                message += "\nFor conversational follow-ups, use the latest relevant exchange above. Answer with say and done. No screen inspection is needed for ordinary conversation.";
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
            if cut {
                message += "\nTheir new words cut your last reply short. Anything not listed did not run.";
            } else if looks > 0 {
                message += "\nIf this shows the whole request is finished, say the verified outcome unless already spoken or silence was requested, then done. Otherwise continue.";
            }
            message += &format!("\n{}", view.line);
            before = std::mem::take(&mut ran);
            looks += 1;

            let mut turn = Turn { major: view.major, window: view.home, guide, controls: view.controls, first: looks == 1, layout, ..Turn::default() };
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
                self.emit(id, "waiting", "Your turn");
                let asked = Instant::now();
                while !cancelled() && asked.elapsed() < Duration::from_secs(600) {
                    thread::sleep(Duration::from_millis(40));
                }
                if stopped() || pending.borrow().is_empty() {
                    return Ok(End::Stopped);
                }
                self.emit(id, "status", "Working");
                continue;
            }
            if turn.ignored && ran.is_empty() && looks == 1 {
                self.free(id);
                return Ok(End::Ignored);
            }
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
                thread::sleep(Duration::from_millis(500));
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
        // They are still talking. The rest of the sentence may change everything.
        let held = Instant::now();
        while turn.first && self.talking.load(Ordering::Acquire) && held.elapsed() < Duration::from_secs(6) {
            if cancelled() {
                return;
            }
            thread::sleep(Duration::from_millis(8));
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
        let outcome = self.step(id, &step, turn, cancelled);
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
                self.speak(id, text);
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

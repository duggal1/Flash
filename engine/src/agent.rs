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
    Done,
    Stopped,
    Ignored,
}
/// What one reply did.
#[derive(Default)]
struct Turn {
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
    /// The first reply to their words. The rest of their sentence may still change it.
    first: bool,
    /// How often its window had moved when this reply's screen was read.
    layout: u64,
    /// Task lines, started when the reply is complete.
    tasks: Vec<String>,
    sketched: bool,
}
/// A reminder. `every` is 0 for once.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Later {
    at: u64,
    every: u64,
    words: String,
}
/// Requests answered once in a single reply that never depends on the screen. The same words
/// run that reply again at once, without waiting for the model.
const HABIT_KEYS: [&str; 9] = ["playpause", "play", "pause", "next", "previous", "brightnessup", "brightnessdown", "mute", "volumeup"];
const HABITS: usize = 300;
fn habit_key(words: &str) -> String {
    words
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
/// True when this reply means the same thing whatever the screen shows.
fn habitual(lines: &[String]) -> bool {
    let steps: Vec<Step> = lines.iter().filter_map(|l| Step::parse(l)?.ok()).collect();
    steps.len() == lines.len()
        && steps.iter().any(|s| s.verb != "say")
        && steps.iter().all(|s| match s.verb {
            "open" | "run" | "flash" | "appearance" | "say" => true,
            "key" => HABIT_KEYS.contains(&s.text.to_lowercase().as_str()),
            _ => false,
        })
}
/// True when a first reply may end without seeing its effect: it never depends on the screen,
/// opens no page that the request is about, and answers nothing about what it opened.
fn blind(lines: &[String]) -> bool {
    let steps: Vec<Step> = lines.iter().filter_map(|l| Step::parse(l)?.ok()).collect();
    let site = steps.iter().any(|s| s.verb == "open" && (s.text.contains('.') || s.text.contains('/') || s.text.contains(':')));
    let opened = steps.iter().any(|s| s.verb == "open");
    let says = steps.iter().any(|s| s.verb == "say");
    habitual(lines) && !site && !(opened && says)
}
#[path = "shortcuts.rs"]
mod shortcuts;
use shortcuts::destination as local_launch;

fn request_words(words: &str) -> String {
    format!("{} ", words.to_lowercase())
}
/// Words that end a request without doing it: "I couldn't", "not yet", "if you want".
fn offer(text: &str) -> bool {
    let lower = text.to_lowercase().replace('’', "'");
    ["want me to", "should i ", "shall i ", "would you like me to", "do you want me to"]
        .iter().any(|phrase| lower.contains(phrase))
}
fn gave_up(said: &str) -> bool {
    let lower = said.to_lowercase().replace('’', "'");
    [
        "couldn't", "could not", "can't", "cannot", "haven't", "have not", "wasn't able", "unable", "not yet",
        "if you want", "if you'd like", "want me to", "should i", "for you to pick", "left it", "left the", "instead",
    ]
    .iter()
    .any(|w| lower.contains(w))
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

struct View {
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
        let read = self.host.native(json!({"cmd":"read"}))?;
        let get = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
        let items: Vec<String> = read["items"]
            .as_array()
            .map(|a| a.iter().filter_map(|i| i.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        let title = get(&read, "title");
        let mut line = format!(
            "In front: {}{}. {}",
            get(&read, "app"),
            if title.is_empty() { String::new() } else { format!(", \"{title}\"") },
            get(&read, "time")
        );
        line += &if items.is_empty() {
            "\nNothing here can be read as text. Write look to see it.".to_owned()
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
            let mut seen = self.host.native(json!({"cmd":"look","settle":settle,"ocr":items.is_empty()}))?;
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
        let controls = read["controls"].as_array().cloned().unwrap_or_default();
        Ok(View { controls, image, hash, line, home })
    }

    fn habits(&self) -> Vec<(String, Vec<String>)> {
        std::fs::read(self.root.join("habits.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
    }
    fn learn(&self, words: &str, lines: Vec<String>) {
        let key = habit_key(words);
        let mut all = self.habits();
        all.retain(|(k, _)| *k != key);
        all.push((key, lines));
        let extra = all.len().saturating_sub(HABITS);
        all.drain(..extra);
        let path = self.root.join("habits.json");
        let part = path.with_extension("part");
        if std::fs::write(&part, json!(all).to_string()).is_ok() {
            let _ = std::fs::rename(part, path);
        }
    }
    /// Runs a known reply, or says there is none. A step that fails is left to the model.
    fn replay(self: &Arc<Self>, id: u64, words: &str, cancelled: &dyn Fn() -> bool) -> Option<Turn> {
        let key = habit_key(words);
        // Replies learned under looser rules are never replayed.
        let launch = local_launch(words);
        let lines = if let Some(name) = launch {
            vec![format!("open {name}")]
        } else {
            self.habits().into_iter().find(|(k, lines)| *k == key && blind(lines))?.1
        };
        let mut turn = Turn::default();
        for line in &lines {
            self.line(id, line, &mut turn, cancelled);
        }
        turn.look |= launch.is_some_and(|name| name.starts_with("https://"));
        self.emit(id, "timing", json!({"habit":launch.is_none(),"local_launch":launch.is_some()}));
        turn.ran.iter().for_each(|step| self.emit(id, "step", step));
        Some(turn)
    }

    /// Starts a request beside the ones already running.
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
        let local = first.trim_end_matches(['.', '!', '?']).to_lowercase();
        if local == "show numbers" || local == "hide numbers" {
            if local == "hide numbers" {
                self.host.native(json!({"cmd":"hide_numbers"}))?;
            } else {
                self.grab(id)?;
                let scene = self.host.native(json!({"cmd":"read"}))?;
                if stopped() { return Ok(End::Stopped); }
                self.host.native(json!({"cmd":"numbers","controls":scene["controls"]}))?;
            }
            return Ok(End::Done);
        }
        let numbered = local.strip_prefix("press number ").or_else(|| {
            local.strip_prefix("press ").filter(|s| shortcuts::badge(s).is_some() || s.starts_with(|c: char| c.is_ascii_digit()))
        });
        let named = ["click button ", "press button ", "focus field "].iter()
            .find_map(|prefix| local.strip_prefix(prefix))
            .filter(|s| !s.is_empty() && !s.contains(" and ") && !s.contains(" then "));
        let target = if let Some(words) = numbered {
            let number = shortcuts::badge(words).ok_or("Invalid button number.")?;
            Some(self.host.native(json!({"cmd":"number","number":number}))?)
        } else if let Some(name) = named {
            self.grab(id)?;
            let scene = self.host.native(json!({"cmd":"read","exact":true}))?;
            self.free(id);
            if scene["complete"] != true {
                return Err("The control list is incomplete. Say show numbers to choose a visible control.".into());
            }
            let mut matches = scene["controls"].as_array().into_iter().flatten().filter(|item| {
                let role = if local.starts_with("focus field ") { item["field"] == true }
                    else { item["role"] == "AXButton" };
                role && item["label"].as_str().is_some_and(|label| label.trim().to_lowercase() == name)
            });
            let item = matches.next().ok_or("No exact control match. Say show numbers.")?;
            if matches.next().is_some() { return Err("Several controls match. Say show numbers.".into()); }
            Some(item.clone())
        } else { None };
        if let Some(target) = target {
            let key = target["key"].as_str().ok_or("Show numbers again first.")?;
            if let Some(what) = caution::click(&target) {
                if !self.permit(id, &format!("Should I {what}?"), &cancelled) { return Ok(End::Stopped); }
            }
            if cancelled() { return Ok(End::Stopped); }
            self.host.native(json!({"cmd":"press","key":key}))?;
            if target["field"] == true { return Ok(End::Done); }
            self.emit(id, "status", "Press sent");
            return Ok(End::Dispatched);
        }
        // A request answered before in one reply that never depends on the screen runs at once.
        let mut ran: Vec<String> = Vec::new();
        let normalized = habit_key(&first);
        let guide = normalized == "guide me" || normalized.starts_with("guide me ");
        if let Some(turn) = (!guide).then(|| self.replay(id, &first, &stopped)).flatten() {
            self.free(id);
            if stopped() { return Ok(End::Stopped); }
            if !turn.look {
                self.brain.remember(format!("They said: {first}"));
                self.brain.remember(format!("You did: {}", turn.ran.join("; ")));
                self.note(&first, &turn.ran.join("; "));
                return Ok(End::Done);
            }
            ran = turn.ran;
        }
        let replayed = !ran.is_empty();
        let drawing = {
            let lower = request_words(&first);
            ["draw", "sketch", "diagram", "illustrat", "map out", "architecture", "paint"].iter().any(|w| lower.contains(w))
        };
        let (mut drawn, mut nudged) = (false, 0);
        let mut request = vec![first];
        let mut before: Vec<String> = Vec::new();
        let mut hash = String::new();
        let (mut looks, mut idle, mut repeats, mut stuck) = (0, 0, 0, 0);
        let mut cut = false;
        // Pictures are slow for the model. One comes only when it writes look.
        let mut wants_picture = false;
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
            let asked = Instant::now();
            if !wants_picture && looks > 0 && !ran.is_empty() {
                // Let the app repaint while other tasks use the mouse.
                thread::sleep(Duration::from_millis(180));
                if cancelled() { continue; }
            }
            self.grab(id)?;
            let mut view = self.look(wants_picture, looks > 0 && !ran.is_empty(), &hash)?;
            if !guide && self.set_home(id, view.home) {
                view = self.look(wants_picture, false, &hash)?;
            }
            let layout = self.moved(id);
            self.free(id);
            let looked = asked.elapsed().as_millis() as u64;
            if stopped() {
                continue;
            }
            let unchanged = view.hash == hash && !hash.is_empty();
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
            }
            if guide {
                message += "\nGuide mode. Only point, say, look and done. Explain the next step, never act.";
            }
            if drawing && !guide && !drawn {
                message += "\nCreate a NEW drawing with sketch now, even if another picture is already visible.";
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
                message += "\nIf this shows the whole request is finished, reply done, after one say if they asked to know something. Otherwise go on with the next command.";
            }
            message += &format!("\n{}", view.line);
            before = std::mem::take(&mut ran);
            looks += 1;

            let mut turn = Turn { window: view.home, guide, controls: view.controls, first: looks == 1, layout, ..Turn::default() };
            let mut line = String::new();
            let mut reply = String::new();
            let asked = Instant::now();
            let mut first = 0;
            let mut hear = |text: &str| {
                if first == 0 {
                    first = asked.elapsed().as_millis() as u64;
                }
                reply.push_str(text);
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
            let session = mind.get_or_insert_with(|| self.brain.mind());
            let result = self.brain.ask(session, &message, view.image.as_deref(), &cancelled, &mut hear);
            if matches!(result, Ok(true)) {
                self.line(id, &line, &mut turn, &cancelled);
                if looks == 1 && turn.ran.is_empty() && turn.said.is_empty() && !turn.prose.is_empty() && !turn.ignored {
                    let answer = format!("say {}", turn.prose);
                    turn.look = false;
                    self.line(id, &answer, &mut turn, &cancelled);
                }
            }
            self.emit(id, "timing", json!({"look_ms":looked,"first_ms":first,"reply_ms":asked.elapsed().as_millis() as u64}));
            if std::env::var_os("FLASH_SHOW_REPLIES").is_some() {
                eprintln!("--- reply {id}.{looks}\n{reply}");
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
            drawn |= turn.sketched;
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
                let lines: Vec<String> = reply.lines().map(str::trim).filter(|l| !l.is_empty() && *l != "done").map(str::to_owned).collect();
                let clean = !ran.iter().any(|r| r.contains("did not work") || r.contains("(not run)"));
                // Done means seen done. Only a first reply that never depends on the screen,
                // and does not answer anything about a page it just opened, ends unseen.
                let blind = looks == 1 && blind(&lines);
                // Saying why it is not done is not doing it. Twice more, with another way.
                if turn.acted || !turn.said.is_empty() {
                    if offer(&turn.said) && nudged >= 3 {
                        return Err("I couldn't finish this request.".into());
                    }
                    if (offer(&turn.said) || (gave_up(&turn.said) && looks > 1)) && nudged < 3 {
                        nudged += 1;
                        ran.push("not finished: you told them you could not do it. Do not give up: try a clearly different way now, like the address bar, the site's own search, cmd+f, a menu, a right click or look for the picture. Say done only when it is really done".into());
                        continue;
                    }
                }
                // They asked for a drawing. Words alone are not one.
                if drawing && !drawn && nudged < 2 && !turn.ignored {
                    nudged += 1;
                    ran.push("not finished: they asked for a drawing, so draw it on the screen now with sketch lines, then done".into());
                    continue;
                }
                if !drawn && drawing && !turn.ignored && nudged >= 2 {
                    return Err("No drawing was produced.".into());
                }
                if !turn.acted && before.iter().any(|s| s.contains("did not work") || s.contains("(not run)")) {
                    return Err("The last step failed. Completion is unverified.".into());
                }
                if !turn.acted || blind {
                    self.free(id);
                    if blind && request.len() == 1 && !replayed && clean {
                        self.learn(&request[0], lines);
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
        if !turn.guide && !matches!(step.verb, "say" | "done" | "look" | "ignore" | "flash" | "later" | "task" | "steer" | "stop" | "code" | "sketch" | "confirm" | "handoff" | "hear" | "captions" | "agents" | "remember" | "forget" | "recall") {
            turn.acted = true;
        }
        match self.step(id, &step, turn, cancelled) {
            Ok(None) => {}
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
                if offer(text) { return Ok(None); }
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
                    turn.look = true;
                    return Ok(Some("they said no".into()));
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
                    turn.look = true;
                    return Ok(Some("they said no".into()));
                }
                let output = self.shell(text, true, cancelled)?;
                turn.look = output != "worked, no output";
                return Ok(Some(output));
            }
            "sketch" => {
                self.host.native(json!({"cmd":"sketch","text":text}))?;
                turn.sketched |= text != "clear";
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
                        turn.look = true;
                        return Ok(Some("they said no".into()));
                    }
                }
                if cancelled() { return Ok(None); }
                if self.moved(id) != turn.layout { return Err("Window moved. Read again.".into()); }
                turn.look = true;
                self.host.native(json!({"cmd":"press","key":target["key"]}))?;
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
                turn.look = true;
                return Ok(Some("they said no".into()));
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
        // Beside other tasks, a page opens in a window of its own.
        let fresh = step.verb == "open" && !self.others(id).is_empty();
        let done = self.host.native(json!({"cmd":"act","verb":step.verb,"at":step.at,"text":text,"fresh":fresh}));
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
        *self.question.lock().unwrap() = Some(Question { grant, asked: Instant::now(), reply });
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
        allow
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
    fn launches_are_exact() {
        assert_eq!(local_launch("Launch Google Chrome."), Some("Google Chrome"));
        for request in ["open safari and search", "do not open safari", "open safari?", "open mail, delete everything", "open safari/"] {
            assert!(local_launch(request).is_none());
        }
    }

    #[test]
    fn press_requires_a_unique_exact_target() {
        let button = json!({"x":10,"y":20,"key":"one"});
        let controls = vec![button.clone(), button];
        assert!(target_at(&controls, &[10.,20.]).is_err());
        assert!(target_at(&controls, &[10.,21.]).unwrap().is_none());
        assert_eq!(target_at(&controls[..1], &[10.,20.]).unwrap().unwrap()["key"], "one");
        assert!(offer("Want me to start with Pablo?"));
        assert!(!offer("The game has started."));
    }

    #[test]
    fn only_replies_that_ignore_the_screen_become_habits() {
        let lines = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(habit_key("Open  Chrome, please!"), "open chrome please");
        assert!(habitual(&lines(&["open Google Chrome"])));
        assert!(habitual(&lines(&["run osascript -e \"set volume output volume 30\"", "say It's at thirty."])));
        assert!(habitual(&lines(&["key playpause"])));
        assert!(gave_up("I couldn't find the bot picker.") && gave_up("I haven’t built the playlist yet."));
        assert!(!gave_up("Done, they're sorted by price.") && !gave_up("It's Tokyo."));
        // A page is opened to be read or used, so it is seen before the request counts as done.
        assert!(blind(&lines(&["open Google Chrome"])) && blind(&lines(&["key playpause"])));
        for unseen in [&["open https://x.com/home"][..], &["open mail.google.com"], &["open Google Chrome", "say I can't read it yet."]] {
            assert!(!blind(&lines(unseen)), "{unseen:?}");
        }
        for bad in [&["say It's Tokyo."][..], &["click 10 20"], &["open Notes", "key cmd+n"], &["type hello"], &["change rm x"], &["open Notes", "nonsense here"]] {
            assert!(!habitual(&lines(bad)), "{bad:?}");
        }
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

//! Steps planned ahead of the screen. Each one finds its own target when it runs, so a single
//! reply can cover what used to take one model call per screen.
use super::*;

/// How long a named control may take to appear after a page or window opened.
const APPEARS: Duration = Duration::from_millis(3000);
/// How long a page that just opened may take to fill before `gather` takes it as it is.
const LOADS: Duration = Duration::from_millis(7000);
pub(super) const STALE: &str = "Control expired, moved or covered. Read the window again.";
const MOST_FRAMES: usize = 6;
const TURNED: &str = "it now says";

/// One screen that `gather` read, and how many wheel lines down the page it was.
pub(super) struct Screen {
    lines: i64,
    rows: Vec<String>,

}

/// How the page went from one read to the next: rows that slid, and rows that are new.
/// A clock, a counter or a fixed side column alone is not movement.
fn drift(before: &Value, after: &Value) -> (usize, usize) {
    let old = rows(before);
    let (mut slid, mut new) = (0, 0);
    for (kind, words, x, y) in rows(after) {
        let mut same = old.iter().filter(|r| r.0 == kind && r.1 == words && (r.2 - x).abs() <= 2).peekable();
        if same.peek().is_none() { new += 1; } else if !same.any(|r| (r.3 - y).abs() <= 2) { slid += 1; }
    }
    (slid, new)
}
fn moved(before: &Value, after: &Value) -> bool {
    let (slid, new) = drift(before, after);
    slid >= 1 || new >= 3
}

fn plain(text: &str) -> String {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `text "Some words" 640 300` as kind, words, x, y.
fn row(item: &str) -> Option<(&str, &str, i64, i64)> {
    let (rest, y) = item.rsplit_once(' ')?;
    let (rest, x) = rest.rsplit_once(' ')?;
    let (kind, words) = rest.split_once(' ')?;
    Some((kind, words.trim_matches('"'), x.parse().ok()?, y.parse().ok()?))
}
fn rows(view: &Value) -> Vec<(&str, &str, i64, i64)> {
    let mut rows: Vec<_> = view["items"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(row).collect();
    rows.sort_by_key(|r| (r.3, r.2));
    rows
}
fn readable(kind: &str) -> bool {
    matches!(kind, "text" | "heading" | "link" | "image" | "cell" | "row")
}

/// "press Bookmark near Storm over the sea" as the control and the words beside it.
fn target(text: &str) -> (String, Option<String>) {
    let lower = text.to_lowercase();
    // The list shows a field as Name = "value". Only the name is the control's own.
    // So are the states it adds after a name.
    let name = |text: &str| {
        let mut text = text.split_once(" = ").map_or(text, |t| t.0).trim().trim_matches('"');
        while let Some(bare) = [" (unchecked)", " (checked)", " (mixed)", " (off)"].iter().find_map(|s| text.strip_suffix(s)) { text = bare.trim_end(); }
        plain(text)
    };
    match lower.find(" near ") {
        Some(n) if n > 0 && text.is_char_boundary(n) && text.is_char_boundary(n + 6) => (name(&text[..n]), Some(plain(&text[n + 6..])).filter(|s| !s.is_empty())),
        _ => (name(text), None),
    }
}
/// The whole name, or that name as whole words inside a longer one, like "12 replies. Reply".
fn named(label: &str, want: &str) -> Option<bool> {
    let label = plain(label);
    if label == want { return Some(true); }
    format!(" {label} ").contains(&format!(" {want} ")).then_some(false)
}

#[derive(Debug, PartialEq)]
enum Found {
    Control(usize),
    /// Plain words on the page that react to a click, like a comment box before it opens.
    Words(i64, i64),
    /// It already shows the result, like "Bookmarked".
    Already(String),
    Nothing,
    Several,
}

fn find(view: &Value, want: &str, near: Option<&str>, kind: &str) -> Found {
    let empty = Vec::new();
    let controls = view["controls"].as_array().unwrap_or(&empty);
    let at = |c: &Value| (c["x"].as_i64().unwrap_or(0), c["y"].as_i64().unwrap_or(0));
    let label = |c: &Value| c["label"].as_str().unwrap_or_default().to_owned();
    let matches: Vec<(usize, bool)> = controls.iter().enumerate().filter(|(_, c)| match kind { "field" => c["field"] == true, "button" => c["role"] == "AXButton", _ => true })
        .filter_map(|(n, c)| named(&label(c), want).map(|exact| (n, exact))).collect();
    let Some(near) = near else {
        let exact: Vec<_> = matches.iter().filter(|m| m.1).collect();
        return match (exact.len(), matches.len()) {
            (1, _) => Found::Control(exact[0].0),
            (0, 1) => Found::Control(matches[0].0),
            (0, 0) => {
                let mut words = rows(view).into_iter().filter(|r| !matches!(kind, "field" | "button") && matches!(r.0, "text" | "heading" | "image" | "cell" | "row"))
                    .filter_map(|r| named(r.1, want).map(|exact| (!exact, r.1.len(), r.2, r.3))).collect::<Vec<_>>();
                words.sort();
                words.first().map_or(Found::Nothing, |w| Found::Words(w.2, w.3))
            }
            // A picture and its title carry the same long name and open the same thing.
            _ => {
                // "Send (⌘Enter)" beside "More send options": the one that begins with the name.
                let begins: Vec<usize> = matches.iter().filter(|m| plain(&label(&controls[m.0])).starts_with(want)).map(|m| m.0).collect();
                if let (true, [one]) = (exact.is_empty(), begins.as_slice()) { return Found::Control(*one); }
                let same: Vec<usize> = if exact.is_empty() { matches.iter().map(|m| m.0).collect() } else { exact.iter().map(|m| m.0).collect() };
                let names: std::collections::HashSet<String> = same.iter().map(|n| plain(&label(&controls[*n]))).collect();
                if want.len() >= 12 && (names.len() == 1 || exact.is_empty()) { Found::Control(same[0]) } else { Found::Several }
            }
        };
    };
    let mut picked: Option<usize> = None;
    for (_, words, _, y) in rows(view) {
        let words = plain(words);
        if !(words.contains(near) || words.len() >= 16 && near.contains(&words)) { continue; }
        // The first such control at or under those words belongs to them.
        let next = matches.iter().filter(|m| at(&controls[m.0]).1 >= y - 12)
            .min_by_key(|m| (at(&controls[m.0]).1, !m.1)).map(|m| m.0);
        let limit = next.map_or(i64::MAX, |n| at(&controls[n]).1);
        // "Bookmarked" in between means this one is done and the next match is a different item's.
        if let Some(done) = controls.iter().filter(|c| c["role"] != "AXLink" && (y - 12..limit).contains(&at(c).1)
            && named(&label(c), want).is_none() && plain(&label(c)).split(' ').any(|w| want.split(' ').next_back().is_some_and(|last| w != last && w.starts_with(last))))
            .min_by_key(|c| at(c).1) {
            return Found::Already(label(done));
        }
        let Some(n) = next else { continue };
        if picked.is_some_and(|p| p != n) { return Found::Several; }
        picked = Some(n);
    }
    picked.map_or(Found::Nothing, Found::Control)
}

impl Runtime {
    /// The window in front after an open or a shortcut is where this reply goes on.
    pub(super) fn follow(&self, id: u64, turn: &mut Turn, front: &Value) {
        turn.controls.clear();
        turn.scene = None;
        turn.major = None;
        turn.tick = None;
        turn.opened = true;
        turn.window = front["pid"].as_i64().zip(front["window"].as_u64()).filter(|(_, w)| *w > 0);
        if turn.window.is_some() && !turn.guide { self.set_home(id, turn.window); }
        turn.layout = self.moved(id);
    }

    fn front(&self) -> Option<(i64, u64)> {
        let w = self.host.native(json!({"cmd":"front_window"})).ok()?;
        w[0].as_i64().zip(w[1].as_u64()).filter(|(_, w)| *w > 0)
    }

    /// Cmd+N opens a window of the same app a moment later. Words typed before it is in front
    /// would land in the old one, so the next step waits for it here.
    pub(super) fn settle(&self, id: u64, turn: &mut Turn, cancelled: &dyn Fn() -> bool) {
        let Some(since) = turn.spawning.take() else { return };
        let Some((pid, window)) = turn.window else { return };
        while !cancelled() && since.elapsed() < Duration::from_millis(400) {
            if let Some((p, w)) = self.front().filter(|f| *f != (pid, window)) {
                if p == pid { self.follow(id, turn, &json!({"pid":p,"window":w})); }
                return;
            }
            wait_for_feedback(Instant::now() + Duration::from_millis(15), cancelled);
        }
    }

    /// A window that is just being resized or is loading reads fine a moment later.
    fn page(&self, id: u64, turn: &mut Turn) -> Result<Value> {
        let started = Instant::now();
        loop {
            match self.page_once(id, turn) {
                Err(why) if why.contains("changed") && started.elapsed() < Duration::from_millis(800) => thread::sleep(Duration::from_millis(40)),
                read => return read,
            }
        }
    }
    fn page_once(&self, id: u64, turn: &mut Turn) -> Result<Value> {
        if let Some((pid, window)) = turn.window {
            if !self.others(id).is_empty() {
                let layout = self.moved(id);
                let view = self.host.native(json!({"cmd":"read_window","pid":pid,"window":window}))?;
                if view.is_object() {
                    if view["sensitive"] == true { return Err("A protected field is on screen.".into()); }
                    if view["pid"] != pid || view["window"] != window || self.moved(id) != layout {
                        return Err("The task window changed. Read it again.".into());
                    }
                    turn.layout = layout;
                    return Ok(view);
                }
            }
        }
        self.grab(id)?;
        let view = self.host.native(json!({"cmd":"read","watch":true,"visual":true}));
        self.free(id);
        let view = view?;
        let front = view["pid"].as_i64().zip(view["window"].as_u64()).filter(|(_, w)| *w > 0);
        // A press or an open of this reply may have put up a sheet or window of the same app.
        if let (Some(now), Some(was)) = (front, turn.window) {
            if now != was && now.0 == was.0 && (turn.presses > 0 || turn.opened) { self.follow(id, turn, &view); }
        }
        if turn.window.is_none() && front.is_some() { self.follow(id, turn, &view); }
        turn.layout = self.moved(id);
        if view["sensitive"] == true { return Err("A protected field is on screen.".into()); }
        if turn.window.is_some_and(|(pid, window)| view["pid"].as_i64() != Some(pid) || view["window"].as_u64() != Some(window)) {
            return Err("The window changed. Read it again.".into());
        }
        Ok(view)
    }

    /// A page is worth looking at once it has something on it and has come to rest.
    pub(super) fn ready(&self, id: u64, turn: &mut Turn, cancelled: &dyn Fn() -> bool) {
        let started = Instant::now();
        let mut last: Option<(Value, Instant)> = None;
        while !cancelled() && started.elapsed() < Duration::from_millis(2500) {
            if let Ok(view) = self.page(id, turn) {
                let full = rows(&view).len() >= 10;
                match &last {
                    Some((then, since)) if !moved(then, &view) && rows(then).len() == rows(&view).len() => {
                        if since.elapsed() >= Duration::from_millis(if full { 120 } else { 900 }) { return; }
                    }
                    _ => last = Some((view, Instant::now())),
                }
            }
            wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
        }
    }

    fn roll(&self, id: u64, turn: &Turn, mut lines: i64) -> Result<()> {
        while lines != 0 {
            let part = lines.clamp(-30, 30);
            lines -= part;
            self.grab(id)?;
            let sent = self.host.native(json!({"cmd":"scroll_here","lines":part,"expected":turn.window}));
            self.free(id);
            if sent?["sent"] != true { return Err("The scroll wasn't sent.".into()); }
        }
        Ok(())
    }

    /// Reads again until the page has moved and come to rest. `None` when it did not move.
    /// `passing` takes the first read full of new rows: more screens follow and overlap it.
    fn rest(&self, id: u64, turn: &mut Turn, before: &Value, passing: bool, cancelled: &dyn Fn() -> bool) -> Result<Option<Value>> {
        let started = Instant::now();
        let mut last = Value::Null;
        while !cancelled() && started.elapsed() < Duration::from_millis(900) {
            let view = self.page(id, turn)?;
            let gone = moved(before, &view);
            if passing && drift(before, &view).1 >= 3 { return Ok(Some(view)); }
            if gone && !last.is_null() && !moved(&last, &view) { return Ok(Some(view)); }
            last = view;
            wait_for_feedback(Instant::now() + Duration::from_millis(if gone { 16 } else { 30 }), cancelled);
        }
        Ok(moved(before, &last).then_some(last))
    }

    /// Scrolls through screens and collects what each one shows. No model call in between.
    pub(super) fn gather(&self, id: u64, step: &Step, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let count = step.at[0];
        if count.fract() != 0. || !(1. ..=12.).contains(&count) { return Err("gather takes 1 to 12 screens".into()); }
        let pictures = step.text.to_lowercase().contains("picture");
        // A page that only just opened fills in over several reads.
        let started = Instant::now();
        let mut still = started;
        let mut view = self.page(id, turn)?;
        while !cancelled() && started.elapsed() < APPEARS {
            let read = rows(&view).iter().filter(|r| readable(r.0)).count();
            if read >= 6 || (!turn.opened && read > 0) { break; }
            wait_for_feedback(Instant::now() + Duration::from_millis(30), cancelled);
            let next = self.page(id, turn)?;
            // A short page that has come to rest is all there is.
            if read == 0 || next["items"] != view["items"] { still = Instant::now(); }
            view = next;
            if still.elapsed() > Duration::from_millis(300) { break; }
        }
        let mut seen = std::collections::HashSet::new();
        let (mut lines, mut screens, mut text) = (0i64, 0, String::new());
        let mut blind = false;
        turn.trail.clear();
        loop {
            if cancelled() { return Err("Stopped".into()); }
            screens += 1;
            let here: Vec<String> = rows(&view).into_iter().filter(|r| readable(r.0)).map(|r| r.1.to_owned()).collect();
            let fresh: Vec<&String> = here.iter().filter(|w| w.chars().count() > 1 && seen.insert((*w).clone())).collect();
            if !fresh.is_empty() && text.len() < 12_000 {
                text += &format!("\nScreen {screens}:");
                for words in fresh { text += &format!("\n- {words}"); }
            }
            if pictures && turn.frames.len() < MOST_FRAMES {
                let frame = self.host.native(json!({"cmd":"look","expected":turn.window,"liveOnly":false,"ocr":false,"width":768}))?;
                if let Some(data) = frame["image"].as_str() { turn.frames.push(data.to_owned()); } else { blind = true; }
            }
            turn.trail.push(Screen { lines, rows: here });
            if screens as f64 >= count { break; }
            // Most of a screen, so nothing between two screens is missed.
            let heights: Vec<i64> = rows(&view).iter().map(|r| r.3).collect();
            let span = heights.last().unwrap_or(&600) - heights.first().unwrap_or(&0);
            let part = (span * 3 / 4 / 40).clamp(6, 24);
            self.roll(id, turn, -part)?;
            let passing = screens as f64 + 1. < count && !pictures;
            let mut next = self.rest(id, turn, &view, passing, cancelled)?;
            // Its frame is there before its content is. Nothing moves until that arrives.
            while next.is_none() && screens == 1 && turn.opened && started.elapsed() < LOADS && !cancelled() {
                view = self.page(id, turn)?;
                self.roll(id, turn, -part)?;
                next = self.rest(id, turn, &view, passing, cancelled)?;
            }
            let Some(next) = next else { text += "\nThe page ends here."; break };
            lines += part;
            view = next;
        }
        self.emit(id, "timing", json!({"gathered":screens,"gather_ms":started.elapsed().as_millis() as u64}));
        if blind { text += "\nSome screens have no picture."; }
        turn.look = true;
        turn.verify_press = false;
        turn.gathered = text;
        Ok(format!("read {screens} screens, listed below"))
    }

    pub(super) fn press_control(&self, id: u64, control: &Value, cancelled: &dyn Fn() -> bool) -> Result<()> {
        self.grab(id)?;
        let result = if cancelled() { Err("Stopped".into()) } else {
            self.host.native(json!({"cmd":"press","key":control["key"]})).map(|_| ())
        };
        self.free(id);
        result
    }

    /// Finds a named control when it runs, waits for it, scrolls back to it, presses it, and
    /// watches what it turned into.
    pub(super) fn press_named(&self, id: u64, kind: &str, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let (want, near) = target(text);
        if want.is_empty() { return Err("press needs the name of a control".into()); }
        // A key or a press of this reply may still be changing the page. Never use the old one.
        if let (false, Some(tick)) = (turn.ran.is_empty() || turn.opened, turn.tick) {
            let _ = self.host.native(json!({"cmd":"reaction","tick":tick,"timeout_ms":300}));
        }
        let started = Instant::now();
        let mut view = self.page(id, turn)?;
        // `gather` noted where those words were. Go straight back there.
        if let Some(near) = &near {
            let there = |words: &str| { let w = plain(words); w.contains(near.as_str()) || w.len() >= 16 && near.contains(&w) };
            if !rows(&view).iter().any(|r| there(r.1)) {
                let back = turn.trail.iter().find(|s| s.rows.iter().any(|r| there(r))).map(|s| s.lines);
                if let (Some(back), Some(now)) = (back, turn.trail.last().map(|s| s.lines)) {
                    self.roll(id, turn, now - back)?;
                    if let Some(next) = self.rest(id, turn, &view, false, cancelled)? { view = next; }
                    // The next search starts from here.
                    let rows = rows(&view).into_iter().map(|r| r.1.to_owned()).collect();
                    turn.trail.push(Screen { lines: back, rows });
                }
            }
        }
        let (mut nudges, mut still) = (0, None::<(Value, Instant)>);
        // Down the page for what is not in view yet, as anyone would. Comments load only when reached.
        let (mut down, mut ended, mut more) = (0, false, 0);
        let mut retries = 0;
        let control = loop {
            if started.elapsed() > LOADS { return Err(format!("Could not locate {want} on a stable page")); }
            if cancelled() { return Err("Stopped".into()); }
            match find(&view, &want, near.as_deref(), kind) {
                Found::Control(n) => {
                    let control = &view["controls"][n];
                    let name = control["label"].as_str().unwrap_or_default();
                    if turn.dead.iter().any(|d| d == name) { return Err(format!("{name} did nothing last time, so it was not pressed again. Take another way")); }
                    match self.press_control(id, control, cancelled) {
                        Err(e) if e == STALE && retries < 2 => {
                            retries += 1;
                            view = self.page(id, turn)?;
                            continue;
                        }
                        result => result?,
                    }
                    break control.clone();
                }
                // A button that is still loading may follow, so words are only used on a page at rest.
                Found::Words(x, y) if still.as_ref().is_some_and(|(then, since): &(Value, Instant)| !moved(then, &view) && since.elapsed() > Duration::from_millis(150)) => {
                    self.grab(id)?;
                    let sent = self.host.native(json!({"cmd":"act","verb":"click","at":[x, y],"text":"","expected":turn.window}));
                    self.free(id);
                    sent?;
                    turn.presses += 1;
                    turn.focused = false;
                    turn.proofs.push(Proof::Never);
                    return Ok("clicked".into());
                }
                Found::Words(..) => {
                    if still.as_ref().is_none_or(|(then, _)| moved(then, &view)) { still = Some((view.clone(), Instant::now())); }
                    wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
                    view = self.page(id, turn)?;
                    continue;
                }
                Found::Already(label) => { turn.proofs.push(Proof::Sure); return Ok(format!("already \"{label}\", nothing pressed")); }
                Found::Several => {
                    let names: Vec<String> = view["controls"].as_array().into_iter().flatten().filter_map(|c| c["label"].as_str().map(|l| (l, c))).filter(|(l, _)| named(l, &want).is_some()).take(8)
                        .map(|(l, c)| format!("{:?} at {} {}", l.chars().take(70).collect::<String>(), c["x"], c["y"])).collect();
                    return Err(format!("several match: {}. Use one whole name, add near and words beside it, or click X Y of the right one", names.join(", ")));
                }
                Found::Nothing => {}
            }
            // Its words are here but its buttons are just below the edge.
            if near.as_ref().is_some_and(|anchor| rows(&view).iter().any(|r| plain(r.1).contains(anchor))) && nudges < 3 {
                nudges += 1;
                self.roll(id, turn, -6)?;
                if let Some(last) = turn.trail.last_mut() { last.lines += 6; }
                if let Some(next) = self.rest(id, turn, &view, false, cancelled)? { view = next; continue; }
            }
            // The page is there and still, and this is not on it: waiting longer finds nothing.
            match &still {
                Some((then, since)) if !moved(then, &view) && !matches!(rows(&view).len(), 0..=2) => {
                    if since.elapsed() > Duration::from_millis(if view["complete"] == true && !turn.opened { 120 } else if ended { 900 } else { 900 }) || down > 0 && !ended {
                        if !ended && down < 72 && view["menu"] != true {
                            self.roll(id, turn, -12)?;
                            if let Some(next) = self.rest(id, turn, &view, false, cancelled)? { view = next; down += 12; } else { ended = true; view = self.page(id, turn)?; }
                            still = Some((view.clone(), Instant::now()));
                            continue;
                        }
                        // Reaching the end made the page longer: comments, more posts.
                        if ended && more < 3 && down > 0 {
                            more += 1;
                            self.roll(id, turn, -12)?;
                            if let Some(next) = self.rest(id, turn, &view, false, cancelled)? {
                                view = next;
                                down += 12;
                                ended = false;
                                still = Some((view.clone(), Instant::now()));
                                continue;
                            }
                        }
                        // Back to where it was, so the list below is the page they were on.
                        if down > 0 { self.roll(id, turn, down)?; }
                        return Err(format!("nothing is called {want}. The screen is listed below, pick from it"));
                    }
                }
                _ => still = Some((view.clone(), Instant::now())),
            }
            if down == 0 && !ended && started.elapsed() >= if turn.opened || !turn.ran.is_empty() { APPEARS } else { Duration::from_millis(400) } {
                return Err(format!("no control called {want} is on screen"));
            }
            wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
            view = self.page(id, turn)?;
        };
        turn.pressed = control["label"].as_str().map(String::from);
        turn.presses += 1;
        turn.focused = control["field"] == true;
        if turn.focused {
            turn.verify_press = false;
            turn.proofs.push(Proof::Neutral);
            return Ok("focused".into());
        }
        turn.verify_press = true;
        turn.proofs.push(Proof::Pressed(control, view));
        Ok("pressed".into())
    }

    /// `fill FIELD | TEXT | BUTTON`: finds the box, types, sends, and sees it go. One line for what
    /// used to be four replies, with the last one often forgotten.
    pub(super) fn fill(self: &Arc<Self>, id: u64, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let mut parts = text.splitn(3, '|').map(str::trim);
        let (field, words) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let button = parts.next().unwrap_or_default().trim_matches('"');
        if words.is_empty() { return Err("write fill FIELD | TEXT | BUTTON".into()); }
        if turn.posted.iter().any(|p| p == words) { return Err("these exact words were already sent once, so nothing was typed. Look for them on the page, or finish".into()); }
        let step = |verb: &'static str, text: &str| Step { verb, at: vec![], text: text.into() };
        let typing = || self.host.native(json!({"cmd":"spot","at":[]})).is_ok_and(|s| matches!(s["role"].as_str(), Some("AXTextField" | "AXTextArea" | "AXSearchField" | "AXComboBox")));
        if !field.is_empty() && !field.eq_ignore_ascii_case("focused") {
            // A box called Search and a button called Search: words go into the box.
            let (name, near) = target(field);
            let boxed = |v: &Value| matches!(find(v, &name, near.as_deref(), "field"), Found::Control(_));
            let mut view = self.page(id, turn)?;
            let since = Instant::now();
            while turn.opened && !boxed(&view) && rows(&view).len() < 12 && since.elapsed() < Duration::from_millis(1200) && !cancelled() {
                wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
                view = self.page(id, turn)?;
            }
            self.press_named(id, if boxed(&view) { "field" } else { "" }, field, turn, cancelled)?;
            // A box like "Add a comment" only becomes a field once it is pressed.
            let since = Instant::now();
            while !turn.focused && !typing() {
                if cancelled() { return Err("Stopped".into()); }
                if since.elapsed() > Duration::from_millis(2500) { return Err(format!("{field} opened, but there is no field to type in yet")); }
                wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
            }
        }
        turn.verify_press = false;
        turn.tick = None;
        let view = self.page(id, turn)?;
        let want = target(field).0;
        if !turn.focused && !typing() { return Err("The field lost focus before typing".into()); }
        let full = !want.is_empty() && rows(&view).iter().any(|r| r.0 == "field" && plain(r.1).starts_with(&want) && !r.1.ends_with("= "));
        if full { self.step(id, &step("key", "cmd+a"), turn, cancelled)?; }
        self.step(id, &step("type", words), turn, cancelled)?;
        turn.unseen = false;
        if button.is_empty() { turn.proofs.push(Proof::Never); turn.look = true; return Ok("typed, not sent".into()); }
        let before = self.page(id, turn)?;
        if matches!(button.to_lowercase().as_str(), "return" | "enter") {
            self.step(id, &step("key", "return"), turn, cancelled)?;
        } else {
            let want = target(button).0;
            let since = Instant::now();
            // It only lights up once there are words. Of several with that name, the one beside the box.
            let mut retries = 0;
            loop {
                if cancelled() { return Err("Stopped".into()); }
                let view = self.page(id, turn)?;
                let head: String = plain(words).chars().take(30).collect();
                let place = rows(&view).iter().find(|r| r.0 == "field" && plain(r.1).contains(head.trim())).map(|r| (r.2, r.3));
                let best = view["controls"].as_array().into_iter().flatten().filter(|c| c["field"] != true)
                    .filter_map(|c| named(c["label"].as_str()?, &want).map(|exact| (c, exact)))
                    .min_by_key(|(c, exact)| (!exact, place.map_or(0, |(x, y)| (c["x"].as_i64().unwrap_or(0) - x).abs() + 2 * (c["y"].as_i64().unwrap_or(0) - y).abs())));
                if let Some((control, _)) = best {
                    match self.press_control(id, control, cancelled) {
                        Err(e) if e == STALE && retries < 2 => { retries += 1; continue; }
                        result => result?,
                    }
                    break;
                }
                if since.elapsed() > Duration::from_millis(2500) { return Err(format!("typed, NOT sent: there is no button called {button} that can be pressed. Send it another way")); }
                wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
            };
            turn.presses += 1;
        }
        turn.unseen = false;
        turn.verify_press = false;
        let since = Instant::now();
        while !cancelled() && since.elapsed() < Duration::from_millis(4000) {
            wait_for_feedback(Instant::now() + Duration::from_millis(60), cancelled);
            let Ok(now) = self.page(id, turn) else { continue };
            let head: String = plain(words).chars().take(40).collect();
            // A search leaves the box or the page. A message stays on the page as words.
            let there = |v: &Value| rows(v).iter().filter(|r| r.0 == "text" && plain(r.1).contains(head.trim())).count();
            if now["title"] == before["title"] && rows(&now).len() > 2 && there(&now) > there(&before)
                && !rows(&now).iter().any(|r| r.0 == "field" && plain(r.1).contains(head.trim())) {
                turn.ran.push("Flash checked: it was sent, the box is clear again".into());
                turn.proofs.clear();
                turn.proofs.push(Proof::Sure);
                return Ok("sent".into());
            }
            if now["title"] != before["title"] || since.elapsed() > Duration::from_millis(700)
                && !rows(&now).iter().any(|r| r.0 == "field" && plain(r.1).contains(head.trim())) {
                turn.proofs.push(Proof::Never);
                turn.look = true;
                // A new page is an answered search, which may be asked again elsewhere.
                if now["title"] == before["title"] { turn.posted.push(words.to_owned()); }
                return Ok("submitted once. Verify the result below. Do not resend".into());
            }
        }
        turn.proofs.push(Proof::Never);
        turn.look = true;
        Err("submission unconfirmed. Inspect the field and destination before any further action".into())
    }

    /// `split A | B | C | D`: each in a window of its own, side by side, all in view.
    pub(super) fn split_view(&self, id: u64, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let mut names: Vec<String> = text.split('|').map(str::trim).filter(|n| !n.is_empty()).map(String::from).collect();
        // Tabs that are already open move into windows of their own, the page as it is.
        let open = if names.len() == 1 && names[0] == "tabs" || names.len() > 1 { self.tabs(cancelled).unwrap_or_default() } else { vec![] };
        let mut moving: Vec<Option<Tab>> = vec![];
        if names.len() == 1 && names[0] == "tabs" {
            let front: Vec<Tab> = open.iter().filter(|t| t.window == 1).cloned().collect();
            let app = front.first().map(|t| t.app.clone()).unwrap_or_default();
            moving = front.into_iter().filter(|t| t.app == app).take(6).map(Some).collect();
            names = moving.iter().flatten().map(|t| t.url.clone()).collect();
        } else {
            for name in names.iter_mut() {
                let tab = place(&open, name).filter(|t| moving.iter().flatten().all(|m| m != *t)).cloned();
                if let Some(t) = &tab { *name = t.url.clone(); }
                moving.push(tab);
            }
        }
        if !(2..=6).contains(&names.len()) { return Err("split takes 2 to 6 pages, apps or open tabs, with | between them, or split tabs for the front window's tabs".into()); }
        let mut homes: Vec<(i64, u64)> = vec![];
        let mut missing = vec![];
        let mut moved = vec![];
        for (i, name) in names.iter().enumerate() {
            if cancelled() { return Err("Stopped".into()); }
            self.grab(id)?;
            let opened = self.host.native(json!({"cmd":"act","verb":"open","at":[],"text":name,"fresh":true}));
            self.free(id);
            match opened.ok().and_then(|o| o["pid"].as_i64().zip(o["window"].as_u64())).filter(|h| h.1 > 0 && !homes.contains(h)) {
                Some(home) => { homes.push(home); moved.extend(moving.get(i).cloned().flatten()); }
                None => missing.push(name.as_str()),
            }
        }
        if homes.len() < 2 { return Err(format!("the windows did not open: {}. A site needs its web address", missing.join(", "))); }
        self.grab(id)?;
        let laid = self.host.native(json!({"cmd":"tile","windows":homes.iter().map(|h| json!([h.0, h.1])).collect::<Vec<_>>()}));
        self.free(id);
        laid?;
        // New windows reorder browser indices. Close originals only by verified identity after tiling.
        if missing.is_empty() {
            moved.sort_by_key(|t: &Tab| std::cmp::Reverse((t.window, t.tab)));
            for tab in &moved { self.tab_do(tab, "close", cancelled)?; }
        }
        self.follow(id, turn, &json!({"pid":homes[0].0,"window":homes[0].1}));
        if missing.is_empty() { turn.proofs.push(Proof::Sure); return Ok(format!("finished and checked: all {} are open side by side in view, each in its own window. The list below shows only the front one, that is normal", homes.len())); }
        turn.proofs.push(Proof::Never);
        turn.look = true;
        Ok(format!("{} windows side by side, but these did not open: {}", homes.len(), missing.join(", ")))
    }

    /// A picture of the work window, the whole screen (`screen`) or X Y W H, kept on the Desktop and
    /// on the clipboard, so `attach` or cmd+v puts it in any message.
    pub(super) fn shot(&self, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let path = desktop("Screenshot", "png");
        let area = area(text);
        let how = match (area, turn.window) {
            (Some(r), _) => format!("-R{r}"),
            (None, Some((_, window))) if text != "screen" && window > 0 => format!("-o -l{window}"),
            _ => String::new(),
        };
        self.shell(&format!("screencapture -x {how} '{path}' && test -s '{path}'"), cancelled)?;
        clip(self, &path, cancelled)?;
        *LAST.lock().unwrap() = path.clone();
        turn.proofs.push(Proof::Sure);
        Ok(format!("saved {path} and put it on the clipboard. attach {path} puts it in a message"))
    }

    /// A screen recording of N seconds (and X Y W H for part of the screen), on the Desktop.
    pub(super) fn film(&self, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let mut words = text.split_whitespace();
        let seconds = words.next().and_then(|n| n.trim_end_matches('s').parse::<f64>().ok()).filter(|n| (1. ..=120.).contains(n))
            .ok_or("film takes the seconds first, 1 to 120")?.ceil() as u64;
        let rest: Vec<&str> = words.collect();
        let how = area(&rest.join(" ")).map(|r| format!("-R{r}")).unwrap_or_default();
        let path = desktop("Screen Recording", "mov");
        self.shell(&format!("screencapture -x -v -V{seconds} {how} '{path}' && test -s '{path}'"), cancelled)?;
        *LAST.lock().unwrap() = path.clone();
        turn.proofs.push(Proof::Sure);
        Ok(format!("recorded {seconds} s into {path}. attach {path} puts it in a message"))
    }

    /// Puts a file into the message or field with the cursor: on the clipboard, then pasted.
    pub(super) fn attach(self: &Arc<Self>, id: u64, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let home = std::env::var("HOME").unwrap_or_default();
        let made = LAST.lock().unwrap().clone();
        let path = text.trim().trim_matches(|c| c == '"' || c == '\'');
        let path = if path.is_empty() { made.as_str() } else { path };
        if path.is_empty() { return Err("attach needs a file, or a shot or film first".into()); }
        let path = path.strip_prefix("~/").map(|p| format!("{home}/{p}")).unwrap_or(path.to_string());
        if path.contains('\'') || path.contains('"') { return Err("that file name can't be attached this way".into()); }
        clip(self, &path, cancelled)?;
        self.step(id, &Step { verb: "key", at: vec![], text: "cmd+v".into() }, turn, cancelled)?;
        // Sending may follow in the same reply; the planner sees the result before done counts.
        turn.proofs.push(Proof::Never);
        thread::sleep(Duration::from_millis(800));
        Ok(format!("pasted {path} where the cursor is. If no attachment shows: press the attach button, then key cmd+shift+g, type {path}, key return, key return"))
    }

    /// Every tab open in the Mac's browsers, read in one go.
    pub(super) fn tabs(&self, cancelled: &dyn Fn() -> bool) -> Result<Vec<Tab>> {
        let out = self.shell(&format!("osascript -l JavaScript -e '{TABS}'"), cancelled)?;
        Ok(out.lines().filter_map(Tab::parse).collect())
    }

    /// Brings one tab to the front of its window and the window to the front, or closes it.
    pub(super) fn tab_do(&self, tab: &Tab, how: &str, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
        self.shell(&format!("osascript -l JavaScript -e '{TABS}' {} {} {} {how} {} {}", quote(&tab.app), tab.window, tab.tab, quote(&tab.window_id), quote(&tab.url)), cancelled)
    }

    pub(super) fn tab_list(&self, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let open = self.tabs(cancelled)?;
        if open.is_empty() { return Ok("no browser tabs are open".into()); }
        Ok(list(&open))
    }

    pub(super) fn tab_show(&self, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let open = self.tabs(cancelled)?;
        let Some(tab) = place(&open, text) else {
            turn.look = true;
            return Err(format!("there is no {text}. Write tab APP WINDOW TAB from this list:\n{}", list(&open)));
        };
        self.tab_do(tab, "show", cancelled)?;
        turn.proofs.push(Proof::Sure);
        Ok(format!("{} is the tab in front now: {}", tab.title, tab.url))
    }

    /// Checks on the live screen what the steps were for, so a finished request needs no second
    /// model call just to be told that it worked. Anything it cannot prove goes to the planner.
    pub(super) fn prove(&self, id: u64, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> bool {
        if turn.confirmed { return true; }
        if turn.look || turn.blocked || turn.guide { return false; }
        let proofs = std::mem::take(&mut turn.proofs);
        let Some(last) = proofs.last() else { return false };
        let never = proofs.iter().any(|p| matches!(p, Proof::Never));
        if never || matches!(last, Proof::Neutral) {
            turn.proofs.push(Proof::Never);
            return false;
        }
        let patience = Duration::from_millis(match last {
            Proof::Open(_) => 1500,
            Proof::Pressed(control, _) if control["role"] == "AXLink" => 2500,
            Proof::Sure => 0,
            _ => 600,
        });
        // Words that were on the screen before prove nothing now.
        if proofs.iter().any(|p| matches!(p, Proof::Typed(words) if shown(words, &turn.items))) {
            turn.proofs.push(Proof::Never);
            return false;
        }
        // A key that only moves has no result of its own beyond the screen answering it.
        if matches!(last, Proof::Moved) && !proofs.iter().any(|p| matches!(p, Proof::Typed(_))) {
            let answered = turn.tick.is_some_and(|tick| self.host.native(json!({"cmd":"reaction","tick":tick,"timeout_ms":180}))
                .is_ok_and(|r| r["changed"] == true));
            if answered && !cancelled() {
                turn.confirmed = true;
                turn.unseen = false;
                turn.ran.push("Flash checked: the screen answered the key".into());
                return true;
            }
            turn.proofs.push(Proof::Never);
            return false;
        }
        let typed = || proofs.iter().filter_map(|p| if let Proof::Typed(words) = p { Some(words) } else { None });
        if matches!(last, Proof::Sure) && typed().next().is_none() {
            turn.confirmed = true;
            turn.unseen = false;
            return true;
        }
        let (began, mut still) = (Instant::now(), None::<(Value, Instant)>);
        while !cancelled() {
            let Ok(now) = self.page(id, turn) else { break };
            let seen = match last {
                Proof::Open(target) => arrived(target, &now).then(|| format!("{} shows it", now["app"].as_str().unwrap_or("the Mac"))),
                Proof::Pressed(control, before) => receipt(control, before, &now),
                _ => Some("the words are in place, not sent".into()),
            };
            if let (Some(seen), true) = (seen, typed().all(|words| shown(words, &now))) {
                turn.verify_press = false;
                // Opened is not used, and typed is not sent. Only a control that changed its own name is a result.
                let result = seen.starts_with(TURNED) && typed().next().is_none() && proofs.len() == 1;
                turn.ran.push(format!("Flash checked: {seen}"));
                if result {
                    turn.confirmed = true;
                    turn.unseen = false;
                } else {
                    turn.proofs.push(Proof::Never);
                }
                return result;
            }
            // Nothing is moving any more and it is not there: the planner has to look.
            match &still {
                Some((then, since)) if !moved(then, &now) && then["window"] == now["window"] => {
                    let changed = !matches!(last, Proof::Pressed(_, before) if !moved(before, &now));
                    if changed && rows(&now).len() > 2 && since.elapsed() > Duration::from_millis(if matches!(last, Proof::Pressed(control, _) if control["role"] == "AXButton") { 120 } else { 250 }) { break; }
                }
                _ => still = Some((now, Instant::now())),
            }
            if began.elapsed() >= patience { break; }
            wait_for_feedback(Instant::now() + Duration::from_millis(16), cancelled);
        }
        turn.proofs.push(Proof::Never);
        false
    }
}

/// What has to be seen before a step counts.
pub(super) enum Proof {
    Open(String),
    Typed(String),
    /// The control, and the screen right before it was pressed.
    Pressed(Value, Value),
    /// The step checked itself, like a command that ended without an error.
    Sure,
    /// A key that moves something. The screen has to answer it.
    Moved,
    /// Only prepares the next step, which would fail without it.
    Neutral,
    Never,
}

/// Keys that move around or open something, and change nothing of the person's.
pub(super) fn neutral(combo: &str) -> bool {
    matches!(combo.to_lowercase().replace("command", "cmd").replace(' ', "").as_str(),
        "cmd+n" | "cmd+t" | "cmd+l" | "cmd+f" | "cmd+k" | "cmd+shift+n" | "cmd+option+n" | "tab" | "esc" | "escape" | "cmd+a" | "cmd+down" | "cmd+right")
}

/// Keys that only move, in a game, a player or a page.
pub(super) fn moves(combo: &str) -> bool {
    matches!(combo.trim().to_lowercase().as_str(), "left" | "right" | "up" | "down" | "space" | "pageup" | "pagedown" | "home" | "end")
}

/// The words are in a field, or on the page. Short ones count only in a field.
fn shown(words: &str, view: &Value) -> bool {
    words.split(['\t', '\n']).map(plain).filter(|p| !p.is_empty()).all(|part| {
        let letters: Vec<char> = part.chars().collect();
        // A long field shows its beginning and its end.
        let head: String = letters.iter().take(40).collect();
        let tail: String = letters[letters.len().saturating_sub(40)..].iter().collect();
        rows(view).iter().any(|r| {
            let seen = plain(r.1);
            // In a field the words may continue the word before them.
            r.0 == "field" && (seen.contains(head.trim()) || seen.contains(tail.trim()))
                || part.len() > 3 && matches!(r.0, "text" | "cell") && format!(" {seen} ").contains(&format!(" {}", head.trim()))
        })
    })
}

/// The app, or a page whose title carries the site or the words that were looked up.
fn arrived(target: &str, view: &Value) -> bool {
    let (app, title) = (plain(view["app"].as_str().unwrap_or_default()), plain(view["title"].as_str().unwrap_or_default()));
    let Some(address) = target.to_lowercase().split_once("://").map(|a| a.1.to_owned()).or_else(|| (target.contains('.') && !target.contains(' ')).then(|| target.to_lowercase())) else {
        let name = plain(target);
        return !app.is_empty() && (app.contains(&name) || name.contains(&app));
    };
    if rows(view).iter().filter(|r| readable(r.0)).count() < 3 { return false; }
    let (host, rest) = address.split_once('/').unwrap_or((&address, ""));
    let query = rest.split_once("q=").or_else(|| rest.split_once("query=")).map(|q| plain(&q.1.split('&').next().unwrap_or_default().replace('+', " ")));
    match query {
        Some(words) if !words.is_empty() => title.contains(&words),
        _ => host.trim_start_matches("www.").split('.').any(|part| title.split(' ').any(|w| w == part) || part.len() > 3 && title.replace(' ', "").contains(part)),
    }
}

/// A control that renames itself, like Bookmark to Bookmarked, is its own receipt. So is a page
/// whose title or heading is now the name that was pressed.
fn receipt(control: &Value, before: &Value, now: &Value) -> Option<String> {
    let name = control["label"].as_str().unwrap_or_default();
    let pressed = plain(name);
    let last = pressed.split(' ').next_back().unwrap_or_default();
    let close = |a: &Value, b: &Value| (a.as_i64().unwrap_or(0) - b.as_i64().unwrap_or(0)).abs() <= 12;
    let near = |v: &Value| -> Vec<Value> {
        v["controls"].as_array().into_iter().flatten()
            .filter(|c| close(&c["x"], &control["x"]) && close(&c["y"], &control["y"]) && c["role"] == control["role"]).cloned().collect()
    };
    let (were, here) = (near(before), near(now));
    let renamed = !here.iter().any(|c| c["label"] == control["label"]);
    if let Some(c) = here.iter().find(|c| renamed && !were.iter().any(|w| w["label"] == c["label"])) {
        let label = c["label"].as_str().unwrap_or_default();
        let (slid, new) = drift(before, now);
        if plain(label).split(' ').any(|w| w != last && w.len() > 2 && !last.is_empty() && w.starts_with(last)) || slid == 0 && new <= 1 {
            return Some(format!("{TURNED} \"{label}\""));
        }
    }
    let shows = |v: &Value| pressed.len() >= 8 && {
        let title = plain(v["title"].as_str().unwrap_or_default());
        title.contains(&pressed) || rows(v).iter().any(|r| r.0 == "heading" && plain(r.1).contains(&pressed))
    };
    (!shows(before) && shows(now)).then(|| format!("\"{name}\" is open"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_counter_or_a_side_column_is_not_movement() {
        let page = |rows: &[(&str, i64)]| json!({"items":rows.iter().map(|(w, y)| format!("text \"{w}\" 500 {y}")).collect::<Vec<_>>()});
        let before = page(&[("Home", 40), ("A post", 200), ("12 views", 220)]);
        assert!(!moved(&before, &page(&[("Home", 40), ("A post", 200), ("13 views", 220)])));
        assert!(moved(&before, &page(&[("Home", 40), ("A post", 90), ("12 views", 110)])));
        assert!(moved(&before, &page(&[("Home", 40), ("One", 90), ("Two", 110), ("Three", 130)])));
        assert!(!moved(&before, &page(&[])));
    }
    #[test]
    fn results_are_proven_from_the_screen_alone() {
        let view = |app: &str, title: &str, items: &[&str]| json!({"app":app,"title":title,"items":items,"controls":[]});
        let page = ["text \"One\" 5 10", "text \"Two\" 5 40", "link \"Three\" 5 70"];
        assert!(arrived("mail", &view("Mail", "Inbox", &[])));
        assert!(!arrived("notes", &view("Mail", "Inbox", &page)));
        assert!(arrived("https://x.com/home", &view("Google Chrome", "Home / X", &page)));
        assert!(!arrived("https://x.com/home", &view("Google Chrome", "Home / X", &[])), "no page yet");
        assert!(!arrived("https://x.com/home", &view("Google Chrome", "Next week", &page)));
        assert!(arrived("https://www.google.com/search?q=flights+to+tokyo", &view("Safari", "flights to tokyo - Google Search", &page)));
        assert!(!arrived("https://www.google.com/search?q=flights+to+tokyo", &view("Safari", "Google", &page)));
        let draft = view("Mail", "", &["field \"Subject: = \"Lunch\"\" 5 10", "text \"5\" 9 9"]);
        assert!(shown("unch", &draft), "words may continue a word");
        assert!(shown("Lunch", &draft) && !shown("Dinner", &draft) && !shown("5", &draft));
    }
    #[test]
    fn a_press_is_proven_only_by_its_own_change() {
        let save = json!({"role":"AXButton","label":"Bookmark","x":700,"y":200});
        assert!(receipt(&save, &feed("Bookmark"), &feed("Bookmark")).is_none());
        assert_eq!(receipt(&save, &feed("Bookmark"), &feed("Bookmarked")).as_deref(), Some("it now says \"Bookmarked\""));
        let link = json!({"role":"AXLink","label":"Black holes explained","x":1,"y":1});
        let open = json!({"title":"Black holes explained - YouTube","items":[],"controls":[]});
        assert!(receipt(&link, &feed("Like"), &open).is_some() && receipt(&link, &open, &open).is_none());
    }
    fn feed(second: &str) -> Value {
        let b = |label: &str, y: i64| json!({"key":format!("{label}{y}"),"role":"AXButton","label":label,"x":700,"y":y});
        json!({"complete":true,"items":["text \"Storm over the sea\" 500 100","text \"Coffee again\" 500 300"],
            "controls":[b("Like",200),b(second,200),b("Bookmark",400),b("12 replies. Reply",400)]})
    }
    #[test]
    fn a_named_control_belongs_to_the_words_above_it() {
        let view = feed("Bookmark");
        assert_eq!(find(&view, "bookmark", Some("storm over the sea"), ""), Found::Control(1));
        assert_eq!(find(&view, "bookmark", Some("coffee again"), ""), Found::Control(2));
        assert_eq!(find(&view, "bookmark", None, ""), Found::Several);
        assert_eq!(find(&view, "reply", None, ""), Found::Control(3));
        // YouTube's comment box is plain words until it is pressed. Two links of one video are one video.
        let video = json!({"complete":false,"items":["text \"Add a comment…\" 95 470"],"controls":[
            {"key":"a","role":"AXLink","label":"Black holes explained 12 minutes","x":1,"y":10},{"key":"b","role":"AXLink","label":"Black holes explained","x":1,"y":90}]});
        assert_eq!(find(&video, "add a comment", None, ""), Found::Words(95, 470));
        assert_eq!(find(&video, "black holes explained", None, ""), Found::Control(1));
        assert_eq!(find(&view, "bookmark", Some("nothing like it"), ""), Found::Nothing);
        // Done already: the next post's button is never pressed instead.
        assert_eq!(find(&feed("Bookmarked"), "bookmark", Some("storm over the sea"), ""), Found::Already("Bookmarked".into()));
        assert_eq!(target("Item spacing = \"8\""), ("item spacing".into(), None));
        assert_eq!(target("Fill near Fill = \"#3366FF\""), ("fill".into(), Some("fill 3366ff".into())));
        assert_eq!(target("Bookmark near Storm, over the Sea"), ("bookmark".into(), Some("storm over the sea".into())));
    }
}

/// Lists every browser tab, or with app, window, tab and how, shows or closes one. JavaScript for
/// Automation, so a browser that is not installed is skipped instead of asked for.
const TABS: &str = r#"function run(a){var o=[];for(var n of ["Google Chrome","Brave Browser","Microsoft Edge","Arc","Safari"]){var p;try{p=Application(n);if(!p.running())continue}catch(e){continue}var s=n=="Safari",w=p.windows();for(var i=0;i<w.length;i++){var t;try{t=w[i].tabs()}catch(e){continue}for(var j=0;j<t.length;j++){if(a.length){if(a[0]==n&&a[4]==String(w[i].id())&&a[2]==j+1){if(a[5]!=t[j].url())throw "the tab changed";if(a[3]=="close"){t[j].close();return "closed"}if(s){w[i].currentTab=t[j]}else{w[i].activeTabIndex=j+1}w[i].index=1;p.activate();return "shown"}continue}o.push([n,i+1,j+1,String(s?t[j].name():t[j].title()).replace(/[\t\n]/g," "),t[j].url(),w[i].id()].join("\t"))}}}if(a.length)throw "that tab is gone";return o.join("\n")}"#;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tab { pub app: String, pub window: usize, pub tab: usize, pub title: String, pub url: String, window_id: String }

impl Tab {
    fn parse(line: &str) -> Option<Tab> {
        let mut part = line.split('\t');
        Some(Tab { app: part.next()?.into(), window: part.next()?.parse().ok()?, tab: part.next()?.parse().ok()?, title: part.next()?.into(), url: part.next()?.into(), window_id: part.next().unwrap_or_default().into() })
    }
}

/// The planner names a tab by its place, `tab APP WINDOW TAB`, as `tabs` listed it. Nothing is guessed.
fn place<'a>(open: &'a [Tab], text: &str) -> Option<&'a Tab> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let [.., window, tab] = words.as_slice() else { return None };
    let app = words[..words.len() - 2].join(" ");
    let app = app.strip_prefix("tab ").unwrap_or(&app);
    let (window, tab) = (window.parse::<usize>().ok()?, tab.parse::<usize>().ok()?);
    open.iter().find(|t| t.app == app && t.window == window && t.tab == tab)
}

fn list(open: &[Tab]) -> String {
    open.iter().map(|t| format!("tab {} {} {}: {} — {}", t.app, t.window, t.tab, t.title, t.url)).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tab_tests {
    use super::*;
    #[test]
    fn the_lists_own_marks_are_not_part_of_a_name() {
        assert_eq!(target("Bookmark (unchecked)").0, "bookmark");
        assert_eq!(target("Bookmark (unchecked) (off) near the pelican"), ("bookmark".into(), Some("the pelican".into())));
        assert_eq!(target("Reply (3)").0, "reply 3");
    }
    #[test]
    fn a_tab_is_named_only_by_its_place() {
        let open: Vec<Tab> = ["Google Chrome\t1\t1\tInbox (3) - Gmail\thttps://mail.google.com/", "Google Chrome\t1\t2\tYouTube\thttps://www.youtube.com/", "Safari\t2\t1\tPull requests\thttps://github.com/pulls", "broken"]
            .iter().filter_map(|l| Tab::parse(l)).collect();
        assert_eq!(open.len(), 3);
        assert_eq!(place(&open, "Google Chrome 1 2").unwrap().title, "YouTube");
        assert_eq!(place(&open, "tab Safari 2 1").unwrap().app, "Safari");
        // Words are never matched against titles: the place is exact or nothing.
        assert!(place(&open, "youtube").is_none());
        assert!(place(&open, "Google Chrome 1 9").is_none());
        assert!(place(&open, "Safari 1 1").is_none());
        assert!(list(&open).starts_with("tab Google Chrome 1 1: Inbox (3) - Gmail"));
    }
}

/// The file the last shot or film made, for a bare attach in the same reply.
static LAST: Mutex<String> = Mutex::new(String::new());

/// A new file on the Desktop, named like macOS names its own.
fn desktop(kind: &str, extension: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let now = std::process::Command::new("/bin/date").arg("+%Y-%m-%d at %H.%M.%S").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    format!("{home}/Desktop/{kind} {now}.{extension}")
}

/// X Y W H from the planner's line, as screencapture wants it.
fn area(text: &str) -> Option<String> {
    let n: Vec<i64> = text.split(|c: char| c.is_whitespace() || c == ',').filter_map(|w| w.parse::<f64>().ok()).map(|v| v.round() as i64).collect();
    (n.len() == 4 && n[2] > 0 && n[3] > 0).then(|| format!("{},{},{},{}", n[0], n[1], n[2], n[3]))
}

/// The file on the clipboard: a picture as a picture, anything else as the file itself.
fn clip(rt: &Runtime, path: &str, cancelled: &dyn Fn() -> bool) -> Result<String> {
    let picture = [".png", ".jpg", ".jpeg"].iter().any(|e| path.to_lowercase().ends_with(e));
    let set = if picture { format!("set the clipboard to (read (POSIX file \"{path}\") as «class PNGf»)") } else { format!("set the clipboard to (POSIX file \"{path}\")") };
    rt.shell(&format!("test -e '{path}' && osascript -e '{set}'"), cancelled).map_err(|e| if e == "the command failed" { format!("there is no file {path}") } else { e })
}

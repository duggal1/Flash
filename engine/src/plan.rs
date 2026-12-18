//! Steps planned ahead of the screen. Each one finds its own target when it runs, so a single
//! reply can cover what used to take one model call per screen.
use super::*;

/// How long a named control may take to appear after a page or window opened.
const APPEARS: Duration = Duration::from_millis(3000);
const MOST_FRAMES: usize = 6;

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
    let name = |text: &str| plain(text.split_once(" = ").map_or(text, |t| t.0));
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
            // A part of a name counts only when the whole window was read.
            (0, 1) if view["complete"] == true => Found::Control(matches[0].0),
            (0, 0 | 1) => Found::Nothing,
            _ => Found::Several,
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
        if let Some(done) = controls.iter().filter(|c| (y - 12..limit).contains(&at(c).1)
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

    fn page(&self, id: u64, turn: &mut Turn) -> Result<Value> {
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
    fn rest(&self, id: u64, turn: &mut Turn, before: &Value, cancelled: &dyn Fn() -> bool) -> Result<Option<Value>> {
        let started = Instant::now();
        let mut last = Value::Null;
        while !cancelled() && started.elapsed() < Duration::from_millis(900) {
            let view = self.page(id, turn)?;
            let gone = moved(before, &view);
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
            let mut next = self.rest(id, turn, &view, cancelled)?;
            // Its frame is there before its content is. Nothing moves until that arrives.
            while next.is_none() && screens == 1 && turn.opened && started.elapsed() < APPEARS && !cancelled() {
                view = self.page(id, turn)?;
                self.roll(id, turn, -part)?;
                next = self.rest(id, turn, &view, cancelled)?;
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
                    if let Some(next) = self.rest(id, turn, &view, cancelled)? { view = next; }
                    // The next search starts from here.
                    let rows = rows(&view).into_iter().map(|r| r.1.to_owned()).collect();
                    turn.trail.push(Screen { lines: back, rows });
                }
            }
        }
        let (mut nudges, mut still) = (0, None::<(Value, Instant)>);
        let control = loop {
            if cancelled() { return Err("Stopped".into()); }
            match find(&view, &want, near.as_deref(), kind) {
                Found::Control(n) => break view["controls"][n].clone(),
                Found::Already(label) => { turn.proofs.push(Proof::Sure); return Ok(format!("already \"{label}\", nothing pressed")); }
                Found::Several => return Err("several controls match, name it exactly or add near and words beside it".into()),
                Found::Nothing => {}
            }
            // Its words are here but its buttons are just below the edge.
            if near.is_some() && nudges < 3 && !turn.trail.is_empty() {
                nudges += 1;
                self.roll(id, turn, -6)?;
                if let Some(last) = turn.trail.last_mut() { last.lines += 6; }
                if let Some(next) = self.rest(id, turn, &view, cancelled)? { view = next; continue; }
            }
            // The page is there and still, and this is not on it: waiting longer finds nothing.
            match &still {
                Some((then, since)) if !moved(then, &view) && !matches!(rows(&view).len(), 0..=2) => {
                    if since.elapsed() > Duration::from_millis(if view["complete"] == true && !turn.opened { 120 } else { 900 }) {
                        return Err(format!("nothing is called {want}. The screen is listed below, pick from it"));
                    }
                }
                _ => still = Some((view.clone(), Instant::now())),
            }
            if started.elapsed() >= if turn.opened || !turn.ran.is_empty() { APPEARS } else { Duration::from_millis(400) } {
                return Err(format!("no control called {want} is on screen"));
            }
            wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
            view = self.page(id, turn)?;
        };
        if cancelled() { return Err("Stopped".into()); }
        self.host.native(json!({"cmd":"press","key":control["key"]}))?;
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

    /// Checks on the live screen what the steps were for, so a finished request needs no second
    /// model call just to be told that it worked. Anything it cannot prove goes to the planner.
    pub(super) fn prove(&self, id: u64, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> bool {
        if turn.confirmed { return true; }
        if turn.look || turn.blocked || turn.guide { return false; }
        let proofs = std::mem::take(&mut turn.proofs);
        let Some(last) = proofs.last() else { return false };
        let never = proofs.iter().any(|p| matches!(p, Proof::Never));
        // Native code saw the keyboard arrive in that field. Putting it there was the request.
        if !never && turn.focused && matches!(last, Proof::Neutral) && !proofs.iter().any(|p| matches!(p, Proof::Typed(_))) {
            turn.confirmed = true;
            turn.unseen = false;
            return true;
        }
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
                _ => Some("the words are in place".into()),
            };
            if let (Some(seen), true) = (seen, typed().all(|words| shown(words, &now))) {
                turn.confirmed = true;
                turn.unseen = false;
                turn.verify_press = false;
                turn.ran.push(format!("Flash checked: {seen}"));
                return true;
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
            return Some(format!("it now says \"{label}\""));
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
        assert_eq!(find(&view, "bookmark", Some("nothing like it"), ""), Found::Nothing);
        // Done already: the next post's button is never pressed instead.
        assert_eq!(find(&feed("Bookmarked"), "bookmark", Some("storm over the sea"), ""), Found::Already("Bookmarked".into()));
        assert_eq!(target("Item spacing = \"8\""), ("item spacing".into(), None));
        assert_eq!(target("Fill near Fill = \"#3366FF\""), ("fill".into(), Some("fill 3366ff".into())));
        assert_eq!(target("Bookmark near Storm, over the Sea"), ("bookmark".into(), Some("storm over the sea".into())));
    }
}

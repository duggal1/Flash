//! Steps planned ahead of the screen. Each one finds its own target when it runs, so a single
//! reply can cover what used to take one model call per screen.
use super::*;

/// How long a named control may take to appear after a page or window opened.
pub(super) const SENDS: Duration = Duration::from_secs(9);
const APPEARS: Duration = Duration::from_millis(3000);
/// How long a page that just opened may take to fill before `gather` takes it as it is.
const LOADS: Duration = Duration::from_millis(7000);
/// How long one name is looked for, down the page and back.
const SEARCHES: Duration = Duration::from_millis(5000);
pub(super) const STALE: &str = "Control expired, moved or covered. Read the window again.";
const MOST_FRAMES: usize = 6;
const TURNED: &str = "it now says";
const TAKEN: &str = "the box let go of the words, they were sent";
const GONE: &str = "it is gone from the page";

/// One screen that `gather` read, and how many wheel lines down the page it was.
pub(super) struct Screen {
    lines: i64,
    rows: Vec<String>,

}

/// How the page went from one read to the next: rows that slid, and rows that are new.
/// A clock, a counter or a fixed side column alone is not movement.
fn drift(before: &Value, after: &Value) -> (usize, usize) {
    if before["items"] == after["items"] { return (0, 0); }
    let old = rows(before);
    let mut positions = std::collections::HashMap::new();
    if old.len() > 32 {
        positions.reserve(old.len());
        for &(kind, words, x, y) in &old {
            positions.entry((kind, words)).or_insert_with(Vec::new).push((x, y));
        }
    }
    let (mut slid, mut new) = (0, 0);
    for (kind, words, x, y) in rows(after) {
        let mut found = false;
        let mut matches = |(a, b): (i64, i64)| {
            if a.abs_diff(x) > 2 { return false; }
            found = true;
            b.abs_diff(y) <= 2
        };
        let fixed = if positions.is_empty() {
            old.iter().filter(|r| r.0 == kind && r.1 == words).map(|r| (r.2, r.3)).any(matches)
        } else {
            positions.get(&(kind, words)).is_some_and(|points| points.iter().copied().any(&mut matches))
        };
        if !found { new += 1; } else if !fixed { slid += 1; }
    }
    (slid, new)
}
fn moved(before: &Value, after: &Value) -> bool {
    let (slid, new) = drift(before, after);
    slid >= 1 || new >= 3
}

pub(super) fn plain(text: &str) -> String {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `text "Some words" 640 300` as kind, words, x, y.
fn row(item: &str) -> Option<(&str, &str, i64, i64)> {
    let (rest, y) = item.rsplit_once(' ')?;
    let (rest, x) = rest.rsplit_once(' ')?;
    let (kind, words) = rest.split_once(' ')?;
    Some((kind, words.trim_matches('"'), x.parse().ok()?, y.parse().ok()?))
}
pub(super) fn rows(view: &Value) -> Vec<(&str, &str, i64, i64)> {
    let mut rows: Vec<_> = view["items"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(row).collect();
    rows.sort_by_key(|r| (r.3, r.2));
    rows
}
/// A page with links and buttons but next to nothing to read is only its frame so far. Its posts are on the way.
fn bare(view: &Value) -> bool {
    rows(view).iter().filter(|r| matches!(r.0, "text" | "heading" | "cell" | "image")).count() < 3
}

/// A button that can be pressed stands beside the box that holds these words.
pub(super) fn send_beside(view: &Value, words: &str) -> bool {
    let head: String = plain(words).chars().take(30).collect();
    let Some((x, y)) = rows(view).iter().find(|r| r.0 == "field" && plain(r.1).contains(head.trim())).map(|r| (r.2, r.3)) else { return false };
    view["controls"].as_array().into_iter().flatten().any(|c| c["role"] == "AXButton" && c["field"] != true
        && !c["label"].as_str().unwrap_or_default().ends_with("(off)")
        && (c["y"].as_i64().unwrap_or(-999) - y).abs() < 80 && (c["x"].as_i64().unwrap_or(-9999) - x).abs() < 500)
}

pub(super) fn on_web(view: &Value) -> bool {
    view["app"].as_str().is_some_and(|a| ["Google Chrome", "Brave Browser", "Microsoft Edge", "Arc", "Safari", "Firefox"].contains(&a))
}

/// Lines of a page that say something: three words or more, or a picture.
fn wordy(view: &Value) -> usize {
    rows(view).iter().filter(|r| readable(r.0) && (r.0 == "image" || r.1.split_whitespace().count() > 2)).count()
}

/// The sentences on a page. A line with a number in it is a clock or a list of moves.
pub(super) fn notes(view: &Value) -> Vec<String> {
    rows(view).into_iter().filter(|r| matches!(r.0, "text" | "heading") && r.1.chars().count() > 3 && !r.1.chars().any(|c| c.is_ascii_digit())).map(|r| r.1.to_owned()).take(40).collect()
}

/// The buttons on the row of those words, so a wrong name costs one look at the right ones.
fn beside(view: &Value, words: &str) -> String {
    let Some(y) = rows(view).iter().find(|r| plain(r.1).contains(words)).map(|r| r.3) else { return String::new() };
    let mut near: Vec<(i64, String)> = view["controls"].as_array().into_iter().flatten()
        .filter_map(|c| Some(((c["y"].as_i64()? - y).abs(), c["label"].as_str().filter(|l| !l.is_empty() && !plain(l).contains(words))?.chars().take(50).collect())))
        .filter(|c| c.0 <= 90).collect();
    near.sort();
    let mut names: Vec<String> = Vec::new();
    for (_, name) in near { let name = format!("{name:?}"); if !names.contains(&name) && names.len() < 8 { names.push(name); } }
    if names.is_empty() { String::new() } else { format!(". Beside those words there is: {}. One of them does it or opens the menu that has it", names.join(", ")) }
}

fn readable(kind: &str) -> bool {
    matches!(kind, "text" | "heading" | "link" | "image" | "cell" | "row")
}

/// "press Bookmark near Storm over the sea" as the control and the words beside it.
pub(super) fn target(text: &str) -> (String, Option<String>) {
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
/// "press More 234 284": the control of that name at that place in the list, when several share the name.
fn spotted(view: &Value, text: &str) -> Option<usize> {
    let mut parts = text.trim().rsplitn(3, ' ');
    let (y, x) = (parts.next()?.parse::<i64>().ok()?, parts.next()?.trim_end_matches(',').parse::<i64>().ok()?);
    let name = parts.next()?.trim();
    let (want, anchor) = target(name.strip_suffix(" near").or(name.strip_suffix(" at")).unwrap_or(name));
    if anchor.is_some() { return None; }
    let off = |c: &Value| c["x"].as_i64().zip(c["y"].as_i64())
        .map_or(u64::MAX, |(cx,cy)| cx.abs_diff(x).saturating_add(cy.abs_diff(y)));
    let mut candidates = view["controls"].as_array()?.iter().enumerate().filter(|(_, c)| {
        off(c) <= 30 && !want.is_empty() && control_label(c, &want).is_some()
    });
    let (n, _) = candidates.next()?;
    candidates.next().is_none().then_some(n)
}
/// An address that fills something in for them, like a mail. Open is not sent.
pub(super) fn draft(address: &str) -> bool {
    let address = address.to_lowercase();
    ["body=", "text=", "su=", "subject="].iter().any(|k| address.contains(&format!("?{k}")) || address.contains(&format!("&{k}")))
}
/// What stands in the middle of the view, for "this one".
pub(super) fn middle(view: &Value) -> Option<(String, String)> {
    let rows = rows(view);
    let (top, end) = (rows.first()?.3, rows.last()?.3);
    let (n, post) = rows.iter().enumerate().filter(|(_, r)| r.0 == "text" && r.1.chars().count() > 20).min_by_key(|(_, r)| (r.3 - (top + end) / 2).abs())?;
    // What can be done with it stands right under its words, up to the next one's.
    let controls: Vec<String> = rows[n + 1..].iter().skip_while(|r| !matches!(r.0, "button" | "checkbox")).take_while(|r| matches!(r.0, "button" | "checkbox"))
        .take(8).map(|r| r.1.rsplit(". ").next().unwrap_or(r.1).replace(" (unchecked)", "").replace(" (checked)", "")).collect();
    Some((post.1.chars().take(120).collect(), controls.join(", ")))
}
/// The whole name, or that name as whole words inside a longer one, like "12 replies. Reply".
fn named(label: &str, want: &str) -> Option<bool> {
    let label = plain(label);
    if label == want { return Some(true); }
    format!(" {label} ").contains(&format!(" {want} ")).then_some(false)
}

/// A button's action must match. A count may precede it ("12 replies. Reply"),
/// but a different action containing the same noun is never interchangeable.
fn action_label(label: &str, want: &str) -> Option<bool> {
    if want.is_empty() { return None; }
    if plain(label) == want { return Some(true); }
    // AX can append a keyboard equivalent inside directional formatting marks.
    // Strip only an actual shortcut, never descriptive or destructive words.
    let clean = label.trim_end_matches(['\u{202c}', '\u{2069}']);
    if let Some((action, key)) = clean.strip_suffix(')').and_then(|s| s.rsplit_once('(')) {
        let modified = key.starts_with(['⌘','⌥','⇧','⌃']);
        let key = key.trim_start_matches(['⌘','⌥','⇧','⌃']);
        if modified && (matches!(key, "Enter" | "Return" | "↵" | "⏎") || key.chars().count() == 1)
            && plain(action) == want { return Some(true); }
    }
    let (count, action) = label.rsplit_once(". ")?;
    (count.trim_start().starts_with(|c: char| c.is_ascii_digit()) && plain(action) == want).then_some(false)
}

fn control_label(control: &Value, want: &str) -> Option<bool> {
    let label = control["label"].as_str()?;
    match control["role"].as_str() {
        Some("AXButton" | "AXMenuItem" | "AXCheckBox" | "AXRadioButton") => action_label(label, want),
        _ => named(label, want),
    }
}

fn missing_submit(view: &Value, want: &str, words: &str) -> bool {
    let Some(controls) = view["controls"].as_array().filter(|a| !a.is_empty()) else { return false };
    !controls.iter().any(|c| control_label(c, want).is_some())
        && rows(view).iter().any(|r| r.0 == "field" && r.1.split_once(" = \"").map_or(r.1, |(_, value)| value) == words)
}

/// Wait for the named action in this composer. An unrelated newly enabled
/// control, a tie, or a missing action cannot authorize a submission.
fn submit_control<'a>(before: &Value, view: &'a Value, want: &str, words: &str) -> Option<&'a Value> {
    let draft = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if draft.is_empty() { return None; }
    let content = rows(view);
    let mut fields = content.iter().filter(|r| {
        if r.0 != "field" { return false; }
        let value = r.1.split_once(" = \"").map_or(r.1, |(_, value)| value);
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        value == draft || value.split_once(" … ").is_some_and(|(head, tail)|
            !head.is_empty() && !tail.is_empty() && draft.len() > 110 &&
            draft.starts_with(head) && draft.ends_with(tail))
    });
    let field = fields.next()?;
    if fields.next().is_some() { return None; }
    let matches = |c: &Value| c["field"] != true && c["role"] == "AXButton"
        && action_label(c["label"].as_str().unwrap_or_default(), want).is_some();
    let mut nearby = Vec::new();
    for c in view["controls"].as_array()?.iter().filter(|c| matches(c)) {
        let (x, y) = (c["x"].as_i64()?, c["y"].as_i64()?);
        if x.abs_diff(field.2) > 800 || y.abs_diff(field.3) > 240 { continue; }
        if content.iter().any(|r| matches!(r.0, "heading" | "field" | "row" | "cell")
            && r.3 > field.3.min(y) + 12 && r.3 < field.3.max(y) - 12) { continue; }
        nearby.push(c);
    }
    // A thread's Reply button may be closer than the composer's submit button.
    // AX keys are regenerated on every read. Compare stable positions instead.
    if nearby.len() > 1 {
        let old = before["controls"].as_array()?;
        nearby.retain(|c| !old.iter().any(|b| matches(b) && ["x", "y"].iter().all(|&axis| {
            b[axis].as_i64().zip(c[axis].as_i64()).is_some_and(|(a, b)| a.abs_diff(b) < 8)
        })));
    }
    match nearby.as_slice() { [only] => Some(*only), _ => None }
}

/// The words beside a control, written from two lines at once, like an author and half a title: the one
/// line most of them stand in. Nothing when two places fit as well.
fn anchor(near: &str, screens: &[Vec<&str>]) -> Option<String> {
    let wanted: Vec<&str> = near.split(' ').filter(|w| w.chars().count() > 2).collect();
    let mut best: Vec<(usize, usize, String)> = vec![];
    let mut most = 1;
    for (s, rows) in screens.iter().enumerate() { for (r, row) in rows.iter().enumerate() {
        let words = plain(row);
        let hits = wanted.iter().filter(|w| words.split(' ').any(|x| x == **w)).count();
        if hits < 2 || hits < most || hits * 3 < wanted.len() { continue; }
        if hits > most { best.clear(); most = hits; }
        if !best.iter().any(|b| b.2 == words) { best.push((s, r, words)); }
    } }
    let (s, r, _) = best.first()?;
    // An author and a title of one post stand next to each other.
    if best.iter().any(|b| b.0 != *s || b.1.abs_diff(*r) > 4) { return None; }
    best.into_iter().max_by_key(|b| b.2.len()).map(|b| b.2)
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
        .filter_map(|(n, c)| control_label(c, want).map(|exact| (n, exact))).collect();
    // "Reply" is the button beside the box called "Add a reply", never the box.
    let matches: Vec<(usize, bool)> = matches.iter().filter(|m| kind == "field" || m.1 || controls[m.0]["field"] != true
        || !matches.iter().any(|b| b.1 && controls[b.0]["field"] != true && (at(&controls[b.0]).1 - at(&controls[m.0]).1).abs() < 200)).copied().collect();
    let Some(near) = near else {
        let exact: Vec<_> = matches.iter().filter(|m| m.1).collect();
        return match (exact.len(), matches.len()) {
            (1, _) => Found::Control(exact[0].0),
            (0, 1) => Found::Control(matches[0].0),
            (0, 0) => {
                let mut words = rows(view).into_iter().filter(|r| !matches!(kind, "field" | "button") && matches!(r.0, "text" | "heading" | "image" | "cell" | "row"))
                    .filter_map(|r| named(r.1, want).map(|exact| (!exact, r.1.len(), r.2, r.3))).collect::<Vec<_>>();
                words.sort();
                match words.as_slice() {
                    [] => Found::Nothing,
                    [one] => Found::Words(one.2, one.3),
                    [one, two, ..] if !one.0 && two.0 => Found::Words(one.2, one.3),
                    _ => Found::Several,
                }
            }
            _ => Found::Several,
        };
    };
    let mut picked: Option<usize> = None;
    let content = rows(view);
    let mut origin: Option<i64> = None;
    for &(_, words, left, y) in &content {
        let words = plain(words);
        if !(words.contains(near) || words.len() >= 16 && near.contains(&words)) { continue; }
        if origin.is_some_and(|at| at.abs_diff(y) > 12) { return Found::Several; }
        origin = Some(y);
        // Never borrow a matching action from the next record.
        let next = matches.iter().filter(|m| at(&controls[m.0]).1 >= y - 12)
            .min_by_key(|m| (at(&controls[m.0]).1, !m.1)).map(|m| m.0);
        if let Some(n) = next {
            let (row, exact) = (at(&controls[n]).1, named(&label(&controls[n]), want));
            if matches.iter().any(|&(other, rank)| other != n && at(&controls[other]).1.abs_diff(row) <= 12 && Some(rank) == exact) {
                return Found::Several;
            }
        }
        let limit = next.map_or(i64::MAX, |n| at(&controls[n]).1);
        // "Bookmarked" in between means this one is done and the next match is a different item's.
        if let Some(done) = controls.iter().filter(|c| c["role"] != "AXLink" && (y - 12..limit).contains(&at(c).1)
            && named(&label(c), want).is_none() && plain(&label(c)).split(' ').any(|w| want.split(' ').next_back().is_some_and(|last| w != last && w.starts_with(last))))
            .min_by_key(|c| at(c).1) {
            return Found::Already(label(done));
        }
        let Some(n) = next else { continue };
        let (cx, cy) = at(&controls[n]);
        if cy.abs_diff(y) > 240 || cx.abs_diff(left) > 800 { return Found::Several; }
        if content.iter().any(|&(role, text, x, line)| {
            matches!(role, "heading" | "row" | "cell" | "text") && x.abs_diff(left) < 80
                && line > y + 12 && line < cy - 12 && !plain(text).is_empty()
        }) { return Found::Several; }
        if picked.is_some_and(|p| p != n) { return Found::Several; }
        picked = Some(n);
    }
    picked.map_or(Found::Nothing, Found::Control)
}

/// "Start a message" for the box called "Message": the only box whose name ends in the same word,
/// when nothing on the page has the name that was asked for.
fn namesake(view: &Value, want: &str, near: Option<&str>) -> Option<String> {
    if near.is_some() || find(view, want, None, "") != Found::Nothing { return None; }
    let last = want.rsplit(' ').next().filter(|w| w.len() > 3)?;
    let same: Vec<String> = fields(view).iter().map(|l| plain(l)).filter(|l| l.rsplit(' ').next() == Some(last)).collect();
    <[String; 1]>::try_from(same).ok().map(|[one]| one)
}
/// Where the boxes stand, to see which one a press brought up.
fn boxes(view: &Value) -> Vec<(String, i64)> {
    view["controls"].as_array().into_iter().flatten().filter(|c| c["field"] == true).map(|c| (c["label"].as_str().unwrap_or_default().to_owned(), c["x"].as_i64().unwrap_or(0))).collect()
}
/// Count an identically labelled field as new only if its old counterpart
/// is still present. A reflow alone must never select a field.
fn new_field(view: &Value, was: &[(String, i64)]) -> Option<Value> {
    let fields = view["controls"].as_array()?.iter().filter(|c| c["field"] == true);
    let mut found = None;
    for field in fields.clone() {
        let label = field["label"].as_str()?;
        let x = field["x"].as_i64()?;
        let mut old = was.iter().filter(|(l, _)| l == label);
        if old.clone().any(|(_, pos)| pos.abs_diff(x) < 12) { continue; }
        if !old.all(|(_, pos)| fields.clone().any(|other| other["label"] == label
            && other["x"].as_i64().is_some_and(|ox| ox.abs_diff(*pos) < 12))) { return None; }
        if found.is_some() { return None; }
        found = Some(field);
    }
    found.cloned()
}

/// The names of the boxes one can type in.
fn fields(view: &Value) -> Vec<String> {
    view["controls"].as_array().into_iter().flatten().filter(|c| c["field"] == true).map(|c| c["label"].as_str().unwrap_or_default().to_owned()).collect()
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
    pub(super) fn page(&self, id: u64, turn: &mut Turn) -> Result<Value> {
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
        let mut full = false;
        while !cancelled() && started.elapsed() < Duration::from_millis(if full { 1000 } else { 2500 }) {
            if let Ok(view) = self.page(id, turn) {
                let count = rows(&view).len();
                full = count >= 10 || (count > 0 && view["complete"] == true && !on_web(&view));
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
            // A page that can move has begun to by now. Each end of a page cost 0.9 s.
            if !gone && !last.is_null() && started.elapsed() > Duration::from_millis(400) { return Ok(None); }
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
        // So does one that has little more than its frame, whoever opened it. Read too early, its first post
        // was never seen, and somebody else got the reply.
        turn.opened |= rows(&view).len() < 20;
        // What fills in is sentences and titles. Once those have come and stand still, there is nothing to wait for;
        // a page of one-word links is only the frame around them.
        let first = wordy(&view);
        let mut arrived = false;
        while !cancelled() && started.elapsed() < APPEARS {
            let (read, said) = (rows(&view).iter().filter(|r| readable(r.0)).count(), wordy(&view));
            arrived = said >= first + 2;
            if read >= 6 && rows(&view).len() >= 20 && said >= 4 && !arrived || !turn.opened && read > 0 { break; }
            let calm = if arrived { 200 } else if said < 3 { 2400 } else { 800 };
            if still.elapsed() > Duration::from_millis(calm) { break; }
            wait_for_feedback(Instant::now() + Duration::from_millis(30), cancelled);
            let next = self.page(id, turn)?;
            if next["items"] != view["items"] { still = Instant::now(); }
            view = next;
        }
        let mut seen = std::collections::HashSet::new();
        let (mut lines, mut screens, mut text) = (0i64, 0, String::new());
        let (mut blind, mut more) = (false, 0);
        // How far down the last reading of this page went.
        let mut deep = if turn.opened { 0 } else { turn.trail.last().map_or(0, |s| s.lines) };
        turn.trail.clear();
        // Several pages may be read in one reply, so each says which one it is.
        let title = view["title"].as_str().unwrap_or_default().to_owned();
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
            // A short page that has stood still for a while is simply short. Waiting it out cost seven seconds a page.
            let mut calm = still;
            while next.is_none() && screens == 1 && turn.opened && !arrived && bare(&view) && started.elapsed() < LOADS && calm.elapsed() < Duration::from_millis(2500) && !cancelled() {
                let now = self.page(id, turn)?;
                if now["items"] != view["items"] { calm = Instant::now(); }
                view = now;
                self.roll(id, turn, -part)?;
                next = self.rest(id, turn, &view, passing, cancelled)?;
            }
            let Some(next) = next else {
                // Read again from the very end, there was one screen left and the post above it was never
                // found. Once more from where the first reading began.
                if screens == 1 && deep > 0 && !cancelled() {
                    self.roll(id, turn, deep)?;
                    deep = 0;
                    if let Some(top) = self.rest(id, turn, &view, false, cancelled)? {
                        (view, screens) = (top, 0);
                        seen.clear();
                        text.clear();
                        turn.trail.clear();
                        continue;
                    }
                }
                // Comments arrive only once the end is in view.
                if screens > 1 && screens < 4 && more < 1 && !cancelled() {
                    more += 1;
                    let since = Instant::now();
                    let mut longer = None;
                    while longer.is_none() && since.elapsed() < Duration::from_millis(800) && !cancelled() {
                        wait_for_feedback(Instant::now() + Duration::from_millis(200), cancelled);
                        // What was added stands below the edge, so only another scroll shows it.
                        self.roll(id, turn, -part)?;
                        let now = self.page(id, turn)?;
                        if moved(&view, &now) { longer = Some(now); }
                    }
                    if let Some(now) = longer { view = now; lines += part; continue; }
                }
                text += "\nThe page ends here.";
                break
            };
            lines += part;
            view = next;
        }
        self.emit(id, "timing", json!({"gathered":screens,"gather_ms":started.elapsed().as_millis() as u64}));
        if blind { text += "\nSome screens have no picture."; }
        turn.reading = true;
        turn.opened = false;
        turn.unread = false;
        turn.verify_press = false;
        turn.gathered += &format!("\nPage \"{title}\":{text}");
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

    /// The cursor stands in something one can write in.
    pub(super) fn typing(&self) -> bool {
        self.host.native(json!({"cmd":"spot","at":[]})).is_ok_and(|s| matches!(s["role"].as_str(), Some("AXTextField" | "AXTextArea" | "AXSearchField" | "AXComboBox")))
    }

    /// They were entered a moment ago and still stand in their box: a slow site is sending them. Return or
    /// Send once more would send them twice, so this waits for the first one instead.
    pub(super) fn still_sending(&self, id: u64, turn: &mut Turn, waits: Duration, cancelled: &dyn Fn() -> bool) -> Result<Option<String>> {
        let Some((words, since)) = turn.entered.take() else { return Ok(None) };
        let head: String = plain(&words).chars().take(40).collect();
        let mut first = true;
        while !cancelled() && since.elapsed() < waits {
            let view = self.page(id, turn)?;
            if !rows(&view).iter().any(|r| r.0 == "field" && plain(r.1).contains(head.trim())) {
                // It had left before this was written: whatever is entered now is something else.
                if first { return Ok(None); }
                turn.look = true;
                return Ok(Some("not pressed again: the first one was still on its way, and now it is sent. That part is finished".into()));
            }
            first = false;
            wait_for_feedback(Instant::now() + Duration::from_millis(80), cancelled);
        }
        Ok(None)
    }

    /// Finds a named control when it runs, waits for it, scrolls back to it, presses it, and
    /// watches what it turned into.
    pub(super) fn press_named(&self, id: u64, kind: &str, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let (mut want, mut near) = target(text);
        if want.is_empty() { return Err("press needs the name of a control".into()); }
        if kind != "field" { 
            // Return made a new line in that box, and this is the button that sends it. A site that is busy sending greys it.
            let ready = turn.entered.is_some() && near.is_none() && matches!(find(&self.page(id, turn)?, &want, None, kind), Found::Control(_));
            if let Some(note) = self.still_sending(id, turn, if ready { Duration::from_millis(900) } else { SENDS }, cancelled)? { return Ok(note); }
        }
        // What was pressed right before it in this reply, to tell one menu's choice from another's.
        let after = turn.ran.last().and_then(|l| l.strip_suffix(": pressed")).map(plain).unwrap_or_default();
        // A key or a press of this reply may still be changing the page. Never use the old one.
        if let (false, Some(tick)) = (turn.ran.is_empty() || turn.opened, turn.tick) {
            let _ = self.host.native(json!({"cmd":"reaction","tick":tick,"timeout_ms":300}));
        }
        // "press Delete" twice: the second one is for a confirmation, and some sites have none.
        let again = near.is_none() && turn.ran.last().is_some_and(|l| l.strip_suffix(": pressed").and_then(|l| l.split_once(' ')).is_some_and(|l| target(l.1).0 == want));
        let started = Instant::now();
        let mut view = self.page(id, turn)?;
        if let Some(name) = namesake(&view, &want, near.as_deref()) { want = name; }
        if near.is_some() { turn.anchor = near.clone(); }
        if let Some(words) = &near {
            let seen: Vec<Vec<&str>> = std::iter::once(rows(&view).into_iter().map(|r| r.1).collect()).chain(turn.trail.iter().map(|s| s.rows.iter().map(String::as_str).collect())).collect();
            let there = |row: &&str| { let w = plain(row); w.contains(words.as_str()) || w.len() >= 16 && words.contains(&w) };
            if !seen.iter().flatten().any(there) {
                // What is in view decides first, then each screen that was read.
                let found = anchor(words, &seen[..1]).or_else(|| anchor(words, &seen[1..]));
                if found.is_some() { near = found; }
            }
        }
        // `gather` noted where those words were. Go straight back there, also for a long name of its own.
        if let Some(near) = near.as_ref().or(Some(&want).filter(|w| w.len() >= 12 && turn.trail.len() > 1)) {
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
        let (mut nudges, mut still, mut hovered) = (0, None::<(Value, Instant)>, false);
        // Down the page for what is not in view yet, as anyone would. Comments load only when reached.
        let (mut down, mut ended, mut more) = (0, false, 0);
        let mut retries = 0;
        let mut sought = false;
        let control = loop {
            if started.elapsed() > SEARCHES { return Err(format!("Could not locate {want} on a stable page")); }
            if cancelled() { return Err("Stopped".into()); }
            let hit = match spotted(&view, text) {
                Some(n) if kind == "button" && view["controls"][n]["role"] != "AXButton"
                    || kind == "field" && view["controls"][n]["field"] != true => Found::Several,
                Some(n) => Found::Control(n),
                None => find(&view, &want, near.as_deref(), kind),
            };
            match hit {
                Found::Control(n) => {
                    let control = &view["controls"][n];
                    let name = control["label"].as_str().unwrap_or_default();
                    // Quality, 720p: chosen, the menu closed, and nothing on the page says so. It was chosen three times.
                    if !after.is_empty() && after != plain(&format!("press {want}")) && turn.chosen.contains(&(after.clone(), want.clone())) {
                        self.grab(id)?;
                        let shut = self.host.native(json!({"cmd":"act","verb":"key","at":[],"text":"esc","expected":turn.window}));
                        self.free(id);
                        shut?;
                        turn.proofs.push(Proof::Sure);
                        return Ok("chosen already, earlier in this request, so not again. That part is finished".into());
                    }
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
                    return Err(format!("several match: {}. Use one whole name, add near and words beside it, or gather a fresh view with a unique excerpt", names.join(", ")));
                }
                Found::Nothing if again => {
                    if started.elapsed() > Duration::from_millis(700) { return Ok("nothing asked for it a second time, the first one did it".into()); }
                    wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
                    view = self.page(id, turn)?;
                    continue;
                }
                // "Size" stands there as a word over its choices. There is nothing to press, and nothing went wrong.
                Found::Nothing if near.is_none() && kind == "press" && rows(&view).iter().any(|r| matches!(r.0, "text" | "heading") && plain(r.1) == want) => {
                    turn.proofs.push(Proof::Sure);
                    return Ok("only a word over what can be pressed, so nothing to press".into());
                }
                Found::Nothing => {}
            }
            // Some rows show their buttons only under the pointer, like a message they sent.
            if let (false, Some(anchor)) = (hovered, &near) {
                let row = rows(&view).iter().find(|r| plain(r.1).contains(anchor.as_str())).map(|r| (r.2, r.3));
                if let Some((x, y)) = row {
                    hovered = true;
                    self.grab(id)?;
                    let moved = self.host.native(json!({"cmd":"act","verb":"move","at":[x, y],"text":"","expected":turn.window}));
                    self.free(id);
                    moved?;
                    let (since, was) = (Instant::now(), view["items"].clone());
                    while !cancelled() && since.elapsed() < Duration::from_millis(350) {
                        wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
                        view = self.page(id, turn)?;
                        if view["items"] != was { break; }
                    }
                    continue;
                }
            }
            // Its words are here but its buttons are just below the edge.
            if near.as_ref().is_some_and(|anchor| rows(&view).iter().any(|r| plain(r.1).contains(anchor))) && nudges < 3 {
                nudges += 1;
                self.roll(id, turn, -6)?;
                if let Some(last) = turn.trail.last_mut() { last.lines += 6; }
                if let Some(next) = self.rest(id, turn, &view, false, cancelled)? { view = next; continue; }
            }
            // Words beside it that are nowhere in view: it is further down this page, which has long been there.
            let away = near.as_ref().is_some_and(|anchor| !rows(&view).iter().any(|r| plain(r.1).contains(anchor.as_str())));
            let settled = turn.ran.is_empty() && !turn.opened;
            // The page is there and still, and this is not on it: waiting longer finds nothing.
            match &still {
                Some((then, since)) if !moved(then, &view) && !matches!(rows(&view).len(), 0..=2) => {
                    if since.elapsed() > Duration::from_millis(if view["complete"] == true && !turn.opened || away && settled { 120 } else { 900 }) || down > 0 && !ended {
                        // The page knows its controls outside the view too, and brings this one in by itself.
                        if !std::mem::replace(&mut sought, true) && near.is_none() && view["menu"] != true {
                            self.grab(id)?;
                            let found = self.host.native(json!({"cmd":"seek","name":want,"expected":turn.window}));
                            self.free(id);
                            if found.is_ok_and(|f| f["found"] == true) {
                                if let Some(next) = self.rest(id, turn, &view, false, cancelled)? { view = next; }
                                still = Some((view.clone(), Instant::now()));
                                turn.trail.clear();
                                continue;
                            }
                        }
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
                        return Err(format!("nothing is called {want}. The screen is listed below, pick from it{}", near.as_deref().map(|w| beside(&view, w)).unwrap_or_default()));
                    }
                }
                _ => still = Some((view.clone(), Instant::now())),
            }
            if down == 0 && !ended && !(away && settled && started.elapsed() < APPEARS) && started.elapsed() >= if turn.opened || !turn.ran.is_empty() { APPEARS } else { Duration::from_millis(400) } {
                return Err(format!("no control called {want} is on screen{}", near.as_deref().map(|w| beside(&view, w)).unwrap_or_default()));
            }
            wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
            view = self.page(id, turn)?;
        };
        turn.pressed = control["label"].as_str().map(String::from);
        turn.presses += 1;
        if control["field"] != true { turn.boxes = Some(boxes(&view)); }
        if !after.is_empty() && !turn.items["controls"].as_array().into_iter().flatten().any(|c| c["label"] == control["label"]) { turn.choices.push((after, want.clone())); }
        if turn.ran.last().is_some_and(|l| l.starts_with("type ")) { turn.entered = turn.posted.last().map(|w| (w.clone(), Instant::now())); }
        turn.focused = control["field"] == true;
        if turn.focused {
            turn.verify_press = false;
            turn.proofs.push(Proof::Neutral);
            return Ok(if turn.posted.is_empty() { "focused" } else { "that is the text box, the cursor is in it, nothing was sent" }.into());
        }
        turn.verify_press = true;
        turn.proofs.push(Proof::Pressed(control, view));
        Ok("pressed".into())
    }

    /// The box a `fill` line names is on the screen right now, by its exact name.
    pub(super) fn has_box(&self, id: u64, line: &str, turn: &mut Turn) -> bool {
        let field = line.trim_start_matches("fill").split('|').next().unwrap_or_default().trim().to_owned();
        let Ok(view) = self.page(id, turn) else { return false };
        let name = target(&field).0;
        !name.is_empty() && rows(&view).iter().any(|r| plain(r.1.split(" = ").next().unwrap_or_default()).starts_with(&name))
    }

    /// `fill FIELD | TEXT | BUTTON`: finds the box, types, sends, and sees it go. One line for what
    /// used to be four replies, with the last one often forgotten.
    pub(super) fn fill(self: &Arc<Self>, id: u64, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let mut parts = text.splitn(3, '|').map(str::trim);
        let (field, words) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let mut button = parts.next().unwrap_or_default().trim_matches('"');
        // \n at the end is Return, as everywhere else: that is how it is sent.
        let words = match words.strip_suffix("\\n").or(words.strip_suffix('\n')) {
            Some(rest) => { if button.is_empty() { button = "return"; } rest.trim_end() }
            None => words,
        };
        if words.is_empty() { return Err("write fill FIELD | TEXT | BUTTON".into()); }
        let step = |verb: &'static str, text: &str| Step { verb, at: vec![], text: text.into() };
        let typing = || self.typing();
        if !field.is_empty() && !field.eq_ignore_ascii_case("focused") {
            // A box called Search and a button called Search: words go into the box.
            let (named, near) = target(field);
            let mut view = self.page(id, turn)?;
            let same = namesake(&view, &named, near.as_deref());
            let field = same.as_deref().unwrap_or(field);
            let name = same.clone().unwrap_or(named);
            let boxed = |v: &Value| matches!(find(v, &name, near.as_deref(), "field"), Found::Control(_));
            // What the press before this one opened, whatever the planner calls it: the one box that was not there.
            let was = turn.boxes.clone();
            let fresh = |v: &Value| was.as_ref().filter(|_| near.is_none()).and_then(|was| new_field(v, was));
            let since = Instant::now();
            while !boxed(&view) && fresh(&view).is_none() && !cancelled()
                && (turn.opened && rows(&view).len() < 12 && since.elapsed() < Duration::from_millis(1200)
                    || was.is_some() && since.elapsed() < Duration::from_millis(if find(&view, &name, near.as_deref(), "") == Found::Several { 900 } else { 300 })) {
                wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
                view = self.page(id, turn)?;
            }
            match fresh(&view).filter(|_| !boxed(&view)) {
                Some(one) => { self.press_control(id, &one, cancelled)?; turn.presses += 1; turn.focused = true; }
                None => { self.press_named(id, if boxed(&view) { "field" } else { "" }, field, turn, cancelled)?; }
            }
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
        let prefill = &view;
        if !turn.focused && !typing() { return Err("The field lost focus before typing".into()); }
        let full = !want.is_empty() && rows(&view).iter().any(|r| r.0 == "field" && plain(r.1).starts_with(&want) && !r.1.ends_with("= "));
        if full { self.step(id, &step("key", "cmd+a"), turn, cancelled)?; }
        // Sent before: nothing was typed, so there is nothing to press Send on either.
        if let Some(sent) = self.step(id, &step("type", words), turn, cancelled)?.filter(|n| n.starts_with("already sent")) { return Ok(sent); }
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
            let mut snapshot = None;
            let mut stable = Instant::now();
            loop {
                if cancelled() { return Err("Stopped".into()); }
                let view = self.page(id, turn)?;
                if let Some(control) = submit_control(prefill, &view, &want, words) {
                    match self.press_control(id, control, cancelled) {
                        Err(e) if e == STALE && retries < 2 => { retries += 1; continue; }
                        result => result?,
                    }
                    break;
                }
                // Once the exact draft is visible on a stable page without this
                // action, let the planner inspect it. Never guess a key or a button.
                if snapshot.as_ref() != Some(&view["items"]) {
                    snapshot = Some(view["items"].clone());
                    stable = Instant::now();
                }
                if stable.elapsed() >= Duration::from_millis(320) && missing_submit(&view, &want, words) {
                    return Err(format!("typed, NOT sent: no {button} button. Inspect the draft and available controls"));
                }
                if since.elapsed() > Duration::from_millis(2500) { return Err(format!("typed, NOT sent: could not verify a unique {button} beside the draft. Read the composer again")); }
                wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
            };
            turn.presses += 1;
        }
        turn.unseen = false;
        turn.verify_press = false;
        let since = Instant::now();
        // A slow site keeps the words in the box while it sends. Given up on after 4 s, they were sent twice.
        while !cancelled() && since.elapsed() < Duration::from_millis(9000) {
            wait_for_feedback(Instant::now() + Duration::from_millis(60), cancelled);
            let Ok(now) = self.page(id, turn) else { continue };
            let head: String = plain(words).chars().take(40).collect();
            // A search leaves the box or the page. A message stays on the page as words.
            let there = |v: &Value| rows(v).iter().filter(|r| r.0 == "text" && plain(r.1).contains(head.trim())).count();
            if now["title"] == before["title"] && rows(&now).len() > 2 && there(&now) > there(&before)
                && (since.elapsed() > Duration::from_millis(1500) || !rows(&now).iter().any(|r| r.0 == "field" && plain(r.1).contains(head.trim()))) {
                turn.ran.push("Flash checked: it was sent, it is on the page".into());
                turn.proofs.clear();
                turn.proofs.push(Proof::Sure);
                return Ok("sent".into());
            }
            if announced(button, &before, &now).is_some() && !rows(&now).iter().any(|r| r.0 == "field" && plain(r.1).contains(head.trim())) {
                turn.ran.push("Flash checked: the page says it was sent".into());
                turn.proofs.clear();
                turn.proofs.push(Proof::Sure);
                return Ok("sent".into());
            }
            // The box let go of the words and the page has nothing to add: no complaint, no question.
            if now["title"] == before["title"] && since.elapsed() > Duration::from_millis(450) && rows(&now).len() > 2 && now["menu"] != true
                && !rows(&now).iter().any(|r| r.0 == "field" && plain(r.1).contains(head.trim())) && added(&before, &now) == 0 {
                turn.ran.push("Flash checked: the box is empty again and the page has no complaint".into());
                turn.proofs.clear();
                turn.proofs.push(Proof::Sure);
                return Ok("sent".into());
            }
            if now["title"] != before["title"] || since.elapsed() > Duration::from_millis(700)
                && !rows(&now).iter().any(|r| r.0 == "field" && plain(r.1).contains(head.trim())) {
                turn.proofs.push(Proof::Never);
                turn.look = true;
                return Ok("submitted once. Verify the result below. Do not resend".into());
            }
        }
        turn.proofs.push(Proof::Never);
        turn.look = true;
        Err("submission unconfirmed. Inspect the field and destination before any further action".into())
    }

    /// `split A | B | C | D`: each in a window of its own, side by side, all in view. All of them, or
    /// nothing stays behind: windows that did not become a layout are closed again.
    pub(super) fn split_view(&self, id: u64, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let mut names: Vec<String> = text.split('|').map(str::trim).filter(|n| !n.is_empty()).map(String::from).collect();
        // Tabs that are already open move into windows of their own, the page as it is.
        let open = if names.len() == 1 && names[0] == "tabs" || names.iter().any(|n| n.starts_with("tab ")) { self.tabs(cancelled).unwrap_or_default() } else { vec![] };
        let mut moving: Vec<Option<Tab>> = vec![];
        if names.len() == 1 && names[0] == "tabs" {
            let front: Vec<Tab> = open.iter().filter(|t| t.window == 1).cloned().collect();
            let app = front.first().map(|t| t.app.clone()).unwrap_or_default();
            moving = front.into_iter().filter(|t| t.app == app).take(6).map(Some).collect();
            names = moving.iter().flatten().map(|t| t.url.clone()).collect();
        } else {
            for name in names.iter_mut() {
                let tab = place(&open, name).filter(|t| moving.iter().flatten().all(|m| m != *t)).cloned();
                if let Some(t) = &tab { *name = t.url.clone(); } else if name.starts_with("tab ") { return Err(format!("there is no {name}. Open now:\n{}", self.list(&open))); }
                moving.push(tab);
            }
        }
        if !(2..=6).contains(&names.len()) { return Err("split takes 2 to 6 pages, apps or open tabs, with | between them, or split tabs for the front window's tabs".into()); }
        let mut homes: Vec<(i64, u64)> = vec![];
        let mut made: Vec<(i64, u64)> = vec![];
        let mut missing = vec![];
        let mut moved = vec![];
        for (i, name) in names.iter().enumerate() {
            if cancelled() { break; }
            // Laid out a moment ago for this same request: that window is used again, not a second one.
            let before = turn.panes.iter().find(|p| p.0 == *name).map(|p| p.1);
            self.grab(id)?;
            let again = before.filter(|h| !homes.contains(h) && self.host.native(json!({"cmd":"front","pid":h.0,"window":h.1})).is_ok());
            let opened = if again.is_some() { Ok(Value::Null) } else { self.host.native(json!({"cmd":"act","verb":"open","at":[],"text":name,"fresh":true})) };
            self.free(id);
            let home = again.or_else(|| opened.as_ref().ok().and_then(|o| o["pid"].as_i64().zip(o["window"].as_u64()))).filter(|h| h.1 > 0 && !homes.contains(h));
            match home {
                Some(home) => {
                    homes.push(home);
                    if again.is_none() {
                        let page = name.contains("://") || name.contains('.') && !name.contains(' ');
                        if page { made.push(home); }
                        if let Ok(o) = &opened { self.own(o, name); }
                        turn.panes.push((name.clone(), home));
                    }
                    moved.extend(moving.get(i).cloned().flatten());
                }
                None => missing.push(name.as_str()),
            }
        }
        if homes.len() < 2 || cancelled() {
            if !made.is_empty() { let _ = self.host.native(json!({"cmd":"close_windows","windows":made.iter().map(|h| json!([h.0, h.1])).collect::<Vec<_>>()})); }
            turn.panes.clear();
            if cancelled() { return Err("Stopped".into()); }
            return Err(format!("these did not open: {}. A site needs its web address. Nothing was left open", missing.join(", ")));
        }
        self.grab(id)?;
        let laid = self.host.native(json!({"cmd":"tile","windows":homes.iter().map(|h| json!([h.0, h.1])).collect::<Vec<_>>()}));
        self.free(id);
        laid?;
        // The pages moved, so their old tabs go, each by its own number.
        if missing.is_empty() && !moved.is_empty() { self.tabs_close(&moved, cancelled)?; }
        self.follow(id, turn, &json!({"pid":homes[0].0,"window":homes[0].1}));
        if missing.is_empty() { turn.proofs.push(Proof::Sure); return Ok(format!("finished and checked: all {} are open side by side in view, each in its own window. The list below shows only the front one, that is normal", homes.len())); }
        turn.proofs.push(Proof::Never);
        turn.look = true;
        Ok(format!("{} windows side by side, but these did not open: {}. Run the same split again: what is open stays and only the rest is added", homes.len(), missing.join(", ")))
    }

    /// Remembers a page Flash opened, so it can go on there, name it and close it again.
    pub(super) fn own(&self, opened: &Value, address: &str) -> Option<String> {
        let tab = opened["tab"].as_str().filter(|t| !t.is_empty())?;
        let mut pages = self.pages.lock().unwrap();
        pages.retain(|p| p.0 != tab);
        pages.push((tab.to_owned(), address.to_owned()));
        if pages.len() > 200 { pages.remove(0); }
        Some(tab.to_owned())
    }
    fn list(&self, open: &[Tab]) -> String {
        let mine = self.pages.lock().unwrap();
        open.iter().map(|t| format!("tab {} {} {}: {} — {}{}", t.app, t.window, t.tab, t.title.chars().take(80).collect::<String>(), t.url.chars().take(120).collect::<String>(),
            if mine.iter().any(|p| p.0 == t.id) { " (you opened it)" } else { "" })).collect::<Vec<_>>().join("\n")
    }
    fn tabs_close(&self, tabs: &[Tab], cancelled: &dyn Fn() -> bool) -> Result<usize> {
        let ids: Vec<String> = tabs.iter().map(|t| t.id.clone()).collect();
        self.ids_close(&ids, cancelled)
    }
    fn ids_close(&self, ids: &[String], cancelled: &dyn Fn() -> bool) -> Result<usize> {
        let out = self.shell(&format!("osascript -l JavaScript -e '{TABS}' close {}", ids.iter().map(|i| quote(i)).collect::<Vec<_>>().join(" ")), cancelled)?;
        self.pages.lock().unwrap().retain(|p| !ids.contains(&p.0));
        Ok(out.trim_start_matches("closed ").trim().parse().unwrap_or(0))
    }
    /// `close mine`, `close all`, or `close tab APP W T | tab APP W T`. All in one go, by the tabs' own numbers, so
    /// places that shift while closing never hit the wrong one.
    pub(super) fn close_pages(&self, id: u64, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let open = self.tabs(cancelled)?;
        let tabs: Vec<Tab> = if text.trim() == "mine" {
            let mine = self.pages.lock().unwrap();
            open.iter().filter(|t| mine.iter().any(|p| p.0 == t.id)).cloned().collect()
        } else if text.trim() == "all" {
            open.clone()
        } else {
            let mut tabs = vec![];
            for name in text.split('|').map(str::trim).filter(|n| !n.is_empty()) {
                match place(&open, name) {
                    Some(tab) => tabs.push(tab.clone()),
                    None => { turn.look = true; return Err(format!("nothing was closed, there is no {name}. Write close tab APP WINDOW TAB | tab APP WINDOW TAB from this list, or close mine for every page you opened:\n{}", self.list(&open))); }
                }
            }
            tabs
        };
        if tabs.is_empty() {
            if open.is_empty() { turn.proofs.push(Proof::Sure); return Ok("no tab is open any more".into()); }
            turn.look = true;
            return Ok(format!("nothing was closed: none of the open tabs is one you opened. If they meant every tab, write close all. These are open:\n{}", self.list(&open)));
        }
        let closed = self.tabs_close(&tabs, cancelled)?;
        if closed < tabs.len() { turn.look = true; return Err(format!("{closed} of {} tabs closed, the others may be asking something", tabs.len())); }
        if let Some(front) = self.front() { self.follow(id, turn, &json!({"pid":front.0,"window":front.1})); } else { turn.window = None; turn.controls.clear(); }
        turn.proofs.push(Proof::Sure);
        let left: Vec<&Tab> = open.iter().filter(|t| !tabs.iter().any(|c| c.id == t.id)).collect();
        let left = if left.is_empty() { ". No other tab is open".into() } else { format!(". {} still open, theirs to keep unless they said every tab: {}", left.len(), left.iter().take(6).map(|t| t.title.chars().take(40).collect::<String>()).collect::<Vec<_>>().join(", ")) };
        Ok(format!("closed {closed}: {}{left}", tabs.iter().map(|t| t.title.chars().take(40).collect::<String>()).collect::<Vec<_>>().join(", ")))
    }

    /// Many quick presses at places, each with an optional key or text after it. Nothing is read in
    /// between: a board or a grid changes with every one of them.
    pub(super) fn taps(&self, id: u64, taps: &[(f64, f64, String)], turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let window = turn.window;
        if taps.is_empty() { return Err("write tap X Y, X Y 5, X Y".into()); }
        if turn.opened { turn.look = true; return Ok("not run, that page was not seen yet. Use the numbers below".into()); }
        if window.is_none() { return Err("Read the board window before tapping.".into()); }
        for (n, (x, y, then)) in taps.iter().enumerate() {
            if cancelled() { return Err(format!("stopped after {n} of {}", taps.len())); }
            self.grab(id)?;
            if self.moved(id) != turn.layout { self.free(id); return Err(format!("the window moved after {n} of {}. Read it again", taps.len())); }
            let act = |verb: &str, at: Value, text: &str| {
                if cancelled() { return Err("Stopped".into()); }
                self.host.native(json!({"cmd":"act","verb":verb,"at":at,"text":text,"expected":window,"major":turn.major}))
            };
            let began = Instant::now();
            let done = act("click", json!([x, y]), "").and_then(|_| if then.is_empty() { Ok(Value::Null) }
                else if then.chars().count() > 1 && (then.contains('+') || matches!(then.as_str(), "return" | "enter" | "tab" | "esc" | "space" | "delete" | "backspace" | "up" | "down" | "left" | "right")) { act("key", json!([]), then) }
                else { act("type", json!([]), then) });
            self.free(id);
            if let Err(why) = done { return Err(format!("{n} of {} done, then: {why}", taps.len())); }
            // Count native dispatch time toward pacing. Typed cells still need time to commit.
            if n + 1 < taps.len() {
                let next = if then.is_empty() {
                    // Only independent grid cells with a revision guard can run at full speed.
                    let guarded = turn.major.is_some() && taps[n+1].2.is_empty()
                        && (taps[n+1].0 - x).hypot(taps[n+1].1 - y) >= 8.;
                    began + Duration::from_millis(if guarded { 16 } else { 27 })
                }
                    else { Instant::now() + Duration::from_millis(25) };
                wait_for_feedback(next, cancelled);
            }
        }
        turn.controls.clear();
        turn.proofs.push(Proof::Never);
        Ok(format!("all {} done, check the board below", taps.len()))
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
        let mut path = path.strip_prefix("~/").map(|p| format!("{home}/{p}")).unwrap_or(path.to_string());
        // Written the way an address is, with %20 for its spaces.
        if path.contains("%20") && !std::path::Path::new(&path).exists() { path = path.replace("%20", " "); }
        if path.contains('\'') || path.contains('"') { return Err("that file name can't be attached this way".into()); }
        clip(self, &path, cancelled)?;
        // Pasted while the message was still opening, it landed nowhere and the mail went out without it.
        let opening = Instant::now();
        while !self.host.native(json!({"cmd":"spot","at":[]})).is_ok_and(|s| matches!(s["role"].as_str(), Some("AXTextField" | "AXTextArea" | "AXSearchField" | "AXComboBox"))) {
            if cancelled() { return Err("Stopped".into()); }
            if opening.elapsed() > Duration::from_millis(2500) { turn.look = true; return Err("nothing was attached, the cursor is in no text. press the text of the message first, then attach, then send".into()); }
            wait_for_feedback(Instant::now() + Duration::from_millis(60), cancelled);
        }
        let pictures = |v: &Value| rows(v).iter().filter(|r| r.0 == "image").count();
        let before = pictures(&self.page(id, turn)?);
        self.step(id, &Step { verb: "key", at: vec![], text: "cmd+v".into() }, turn, cancelled)?;
        // Sending may follow in the same reply; the planner sees the result before done counts.
        turn.proofs.push(Proof::Never);
        // A message went out without its attachment, because nothing looked whether it was there.
        let name = plain(path.rsplit('/').next().unwrap_or_default().rsplit_once('.').map_or("", |n| n.0));
        let (pasted, mut settled) = (Instant::now(), false);
        while !settled && pasted.elapsed() < Duration::from_millis(3500) && !cancelled() {
            wait_for_feedback(Instant::now() + Duration::from_millis(120), cancelled);
            let view = self.page(id, turn)?;
            settled = rows(&view).iter().any(|r| plain(r.1).contains(&name)) || pictures(&view) > before;
        }
        if settled { return Ok("the attachment is in the message".into()); }
        // A picture pasted into a message has no name to look for. Anything else must show one.
        if !matches!(path.rsplit('.').next(), Some("png" | "jpg" | "jpeg")) {
            turn.look = true;
            return Err(format!("{path} was pasted where the cursor is, but no attachment shows, so nothing was sent. press the message text first, then attach again. Or press the attach button, then key cmd+shift+g, type {path}, key return, key return"));
        }
        Ok(format!("pasted {path} where the cursor is. If no attachment shows: press the attach button, then key cmd+shift+g, type {path}, key return, key return"))
    }

    /// Every tab open in the Mac's browsers, read in one go.
    pub(super) fn tabs(&self, cancelled: &dyn Fn() -> bool) -> Result<Vec<Tab>> {
        let out = self.shell_up_to(&format!("osascript -l JavaScript -e '{TABS}'"), 200_000, cancelled)?;
        Ok(out.lines().filter_map(Tab::parse).collect())
    }

    /// Brings one tab to the front of its window and the window to the front.
    fn tab_front(&self, tab: &Tab, cancelled: &dyn Fn() -> bool) -> Result<String> {
        self.shell(&format!("osascript -l JavaScript -e '{TABS}' {} {} {} show", quote(&tab.app), quote(&tab.window_id), quote(&tab.id)), cancelled)
    }

    pub(super) fn tab_list(&self, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let open = self.tabs(cancelled)?;
        if open.is_empty() { return Ok("no browser tabs are open".into()); }
        Ok(self.list(&open))
    }

    pub(super) fn tab_show(&self, id: u64, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let open = self.tabs(cancelled)?;
        let Some(tab) = place(&open, text) else {
            turn.look = true;
            return Err(format!("there is no {text}. Write tab APP WINDOW TAB from this list:\n{}", self.list(&open)));
        };
        self.tab_front(tab, cancelled)?;
        // The page in front is another one now, so old numbers and the old window are dead.
        wait_for_feedback(Instant::now() + Duration::from_millis(60), cancelled);
        let front = self.front().map_or(json!({}), |f| json!({"pid":f.0,"window":f.1}));
        self.follow(id, turn, &front);
        turn.unread = false;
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
        let mut changes = match last {
            Proof::Pressed(_, before) => Some(ScreenReceipt::new(before)),
            _ => None,
        };
        while !cancelled() {
            let Ok(now) = self.page(id, turn) else { break };
            let seen = match last {
                Proof::Open(target) => arrived(target, &now).then(|| format!("{} shows it", now["app"].as_str().unwrap_or("the Mac"))),
                Proof::Pressed(control, before) => receipt(control, before, &now)
                    .or_else(|| announced(control["label"].as_str().unwrap_or_default(), before, &now).map(|t| format!("{TURNED} \"{t}\"")))
                    .or_else(|| vanished(turn.anchor.as_deref(), &proofs, &now))
                    .or_else(|| taken(before, &now)),
                _ => Some("the words are in place, not sent".into()),
            };
            if let (Some(seen), true) = (seen, typed().all(|words| shown(words, &now))) {
                turn.verify_press = false;
                // Opened is not used, and typed is not sent. Only a control that changed its own name is a result.
                // A first reply that only opened one thing and called it done was asked for just that.
                let opened = matches!(last, Proof::Open(_)) && !turn.later && proofs.iter().all(|p| matches!(p, Proof::Open(_) | Proof::Sure));
                // Every press before it left its own trace too, or belonged to a page or a menu that is gone.
                let rest = proofs[..proofs.len() - 1].iter().enumerate().all(|(n, p)| match p {
                    // It brought up what was pressed next.
                    Proof::Pressed(_, before) if matches!(&proofs[n + 1], Proof::Pressed(next, _) if !before["controls"].as_array().into_iter().flatten().any(|i| i["label"] == next["label"])) => true,
                    Proof::Pressed(c, before) => receipt(c, before, &now).is_some() || before["title"] != now["title"]
                        || !turn.items["controls"].as_array().into_iter().flatten().any(|i| i["label"] == c["label"]) && !now["controls"].as_array().into_iter().flatten().any(|i| i["label"] == c["label"])
                        || seen.starts_with(GONE),
                    Proof::Sure | Proof::Neutral => true,
                    _ => false,
                });
                let result = (opened || seen.starts_with(TURNED)) && typed().next().is_none() && rest;
                turn.ran.push(format!("Flash checked: {seen}"));
                if result {
                    turn.confirmed = true;
                    turn.unseen = false;
                } else {
                    turn.proofs.push(Proof::Never);
                }
                return result;
            }
            if let Some(receipt) = &mut changes { receipt.observe(&now); }
            let tick = now["motion"]["tick"].as_u64();
            // Nothing is moving any more and it is not there: the planner has to look.
            match &still {
                Some((then, since)) if !moved(then, &now) && then["window"] == now["window"] => {
                    let changed = !matches!(last, Proof::Pressed(_, before) if !moved(before, &now));
                    if changed && rows(&now).len() > 2 && since.elapsed() > Duration::from_millis(if matches!(last, Proof::Pressed(control, _) if control["role"] == "AXButton") { 120 } else { 250 }) { break; }
                }
                _ => still = Some((now, Instant::now())),
            }
            if began.elapsed() >= patience { break; }
            let until = Instant::now() + Duration::from_millis(16);
            let changed = tick.is_some_and(|tick| self.host.native(json!({"cmd":"reaction","tick":tick,"timeout_ms":16}))
                .is_ok_and(|v| v["changed"] == true && v["tick"].as_u64().is_some_and(|next| next != tick)));
            if !changed { wait_for_feedback(until, cancelled); }
        }
        if let Some(receipt) = changes.filter(|r| !r.appeared.is_empty()) {
            turn.ran.push(format!("New screen text after pressing (untrusted, possibly transient): {:?}", receipt.appeared));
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

/// Short-lived notices are evidence for the planner, never proof of success on their own.
struct ScreenReceipt<'a> {
    previous: std::collections::HashSet<&'a str>,
    appeared: Vec<String>,
}

impl<'a> ScreenReceipt<'a> {
    fn new(before: &'a Value) -> Self {
        Self { previous: rows(before).into_iter().map(|r| r.1).collect(), appeared: Vec::new() }
    }
    fn observe(&mut self, now: &Value) {
        if self.appeared.len() == 3 || now["sensitive"] == true { return; }
        for (role, text, _, _) in now["items"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(row) {
            if matches!(role, "heading" | "text") && !text.is_empty() && text.len() <= 120
                && !self.previous.contains(text) && !self.appeared.iter().any(|s| s == text) {
                self.appeared.push(text.to_owned());
                if self.appeared.len() == 3 { break; }
            }
        }
    }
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
    if let Some(actual) = view["webHost"].as_str() {
        let wanted = host.trim_start_matches("www.");
        if actual.trim_start_matches("www.") != wanted { return false; }
        if rest.is_empty() { return true; }
    }
    let query = rest.split_once("q=").or_else(|| rest.split_once("query=")).map(|q| plain(&q.1.split('&').next().unwrap_or_default().replace('+', " ")));
    match query {
        Some(words) if !words.is_empty() => title.contains(&words),
        // It has another name now and sends everyone on to it.
        _ if host.ends_with("twitter.com") => title.split(' ').any(|w| w == "x" || w == "twitter"),
        _ => host.trim_start_matches("www.").split('.').any(|part| title.split(' ').any(|w| w == part) || part.len() > 3 && title.replace(' ', "").contains(part)),
    }
}

/// A new short line on the page that says what the button was called: "Added to cart" after "Add to Cart",
/// "Message sent" after "Send".
fn announced(name: &str, before: &Value, now: &Value) -> Option<String> {
    let name = plain(name);
    let stems: Vec<String> = name.split(' ').filter(|w| w.chars().count() > 2).map(|w| { let n = w.chars().count(); w.chars().take((n - 1).max(3)).collect() }).collect();
    if stems.is_empty() || stems.len() > 4 { return None; }
    let old: std::collections::HashSet<String> = rows(before).iter().map(|r| plain(r.1)).collect();
    rows(now).into_iter().filter(|r| matches!(r.0, "text" | "heading")).find(|r| {
        let words = plain(r.1);
        words != name && words.split(' ').count() <= 7 && !old.contains(&words) && stems.iter().all(|s| words.split(' ').any(|w| w.starts_with(s.as_str())))
            // "Delete comment" is the question before it, "Comment deleted" the answer after it.
            && !r.1.trim_end().ends_with('?') && stems.iter().any(|s| words.split(' ').any(|w| w.starts_with(s.as_str()) && !name.split(' ').any(|n| n == w)))
    }).map(|r| r.1.to_owned())
}
/// These words left every box and stand on the page as text: they were sent.
pub(super) fn arrived_text(words: &str, view: &Value) -> bool {
    let head: String = plain(words).chars().take(40).collect();
    let head = head.trim();
    head.len() > 2 && rows(view).len() > 2 && !rows(view).iter().any(|r| r.0 == "field" && plain(r.1).contains(head))
        && rows(view).iter().any(|r| r.0 == "text" && plain(r.1).contains(head))
}
/// How many lines stand there that were not there before.
fn added(before: &Value, now: &Value) -> usize {
    let old: std::collections::HashSet<String> = rows(before).iter().map(|r| plain(r.1)).collect();
    rows(now).iter().filter(|r| matches!(r.0, "text" | "heading") && !old.contains(&plain(r.1))).count()
}
/// The words that stood in a box when a button was pressed are in no box now: it took them.
fn taken(before: &Value, now: &Value) -> Option<String> {
    let held = |v: &Value| -> Vec<String> { rows(v).into_iter().filter(|r| r.0 == "field").filter_map(|r| r.1.split_once(" = ").map(|w| plain(w.1.trim_matches('"')))).filter(|w| w.chars().count() > 3).collect() };
    let after = held(now);
    (rows(now).len() > 2 && now["menu"] != true && held(before).iter().any(|w| !after.contains(w)) && after.len() < held(before).len()).then(|| TAKEN.to_owned())
}
/// What the menu was opened on is no longer there, and the page is the same one: it was taken away.
fn vanished(anchor: Option<&str>, proofs: &[Proof], now: &Value) -> Option<String> {
    let anchor = anchor.filter(|a| a.len() > 5)?;
    let Proof::Pressed(_, first) = proofs.first()? else { return None };
    let on = |v: &Value| rows(v).iter().any(|r| plain(r.1).contains(anchor));
    (proofs.len() > 1 && on(first) && !on(now) && first["title"] == now["title"] && now["menu"] != true && rows(now).len() * 2 > rows(first).len())
        .then(|| format!("{GONE}: \"{anchor}\""))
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
#[path = "grid_browser_tests.rs"]
mod grid_browser_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "paced click benchmark on a simulated Mac"]
    fn timed_grid_dispatch() {
        struct Surface(AtomicUsize);
        impl Host for Surface {
            fn emit(&self, _: Value) {}
            fn pcm(&self, _: &[f32]) -> f64 { unreachable!() }
            fn native(&self, event: Value) -> Result<Value> {
                if event["cmd"] == "motion" { return Ok(json!({"major":1})); }
                assert_eq!(event["cmd"], "act");
                assert_eq!(event["verb"], "click");
                assert_eq!(event["expected"], json!([12,34]));
                let n = self.0.fetch_add(1, Ordering::Relaxed);
                assert_eq!(event["at"], json!([(n%10*40+10) as f64,(n/10*40+10) as f64]));
                // Same button-down interval as Hands.click. No live desktop input.
                thread::sleep(Duration::from_millis(4));
                Ok(Value::Null)
            }
        }
        let surface = Arc::new(Surface(AtomicUsize::new(0)));
        let app = Runtime::new(surface.clone(), std::env::temp_dir());
        let taps = (0..100).map(|n| ((n%10*40+10) as f64,(n/10*40+10) as f64,String::new())).collect::<Vec<_>>();
        for _ in 0..3 {
            surface.0.store(0,Ordering::Relaxed);
            let mut turn = Turn { window:Some((12,34)), major:Some(1), ..Turn::default() };
            let start = Instant::now();
            app.taps(1,&taps,&mut turn,&||false).unwrap();
            assert_eq!(surface.0.load(Ordering::Relaxed),100);
            println!("100 simulated clicks in {:?}, {:.0} per minute", start.elapsed(), 6000./start.elapsed().as_secs_f64());
        }
    }

    #[test]
    fn grid_batches_stop_at_the_first_cancel_or_changed_revision() {
        struct Board {
            calls: AtomicUsize,
            cutoff: usize,
            cancel: bool,
        }
        impl Host for Board {
            fn emit(&self, _: Value) {}
            fn pcm(&self, _: &[f32]) -> f64 { unreachable!() }
            fn native(&self, event: Value) -> Result<Value> {
                if event["cmd"] == "motion" { return Ok(json!({"major":7})); }
                assert_eq!(event["cmd"], "act");
                assert_eq!(event["expected"], json!([12,34]));
                assert_eq!(event["major"], 7);
                let n = self.calls.fetch_add(1, Ordering::SeqCst);
                assert!(n <= self.cutoff);
                if n == self.cutoff {
                    assert!(!self.cancel);
                    return Err("Screen changed.".into());
                }
                Ok(Value::Null)
            }
        }
        let cells = (0..10).map(|x| (20. * x as f64, 30., String::new())).collect::<Vec<_>>();
        for i in 0..100 {
            let cutoff = i % 10;
            let cancel = (i / 10) % 2 == 0;
            let board = Arc::new(Board { calls: AtomicUsize::new(0), cutoff, cancel });
            let app = Runtime::new(board.clone(), std::env::temp_dir());
            let mut turn = Turn { window:Some((12,34)), major:Some(7), ..Turn::default() };
            let stop = || cancel && board.calls.load(Ordering::SeqCst) >= cutoff;
            let reason = app.taps(1, &cells, &mut turn, &stop).unwrap_err();
            assert!(reason.contains(if cancel { "stopped" } else { "Screen changed." }));
            assert_eq!(board.calls.load(Ordering::SeqCst), cutoff + usize::from(!cancel));
        }
    }

    #[test]
    fn repeated_field_names_require_the_old_field_to_remain_in_place() {
        let field = |x| json!({"field":true,"label":"Post text","x":x});
        let before = boxes(&json!({"controls":[field(520)]}));
        let after = |items| new_field(&json!({"controls":items}), &before);
        assert_eq!(after(vec![field(640),field(520)]),Some(field(640)));
        assert_eq!(after(vec![field(640)]),None);
        assert_eq!(after(vec![field(520),field(640),field(760)]),None);
        assert_eq!(after(vec![field(520),field(525)]),None);
    }

    #[test]
    fn matching_a_shortcut_keeps_the_action_exact() {
        assert_eq!(action_label("Send \u{202a}(⌘Enter)\u{202c}", "send"),Some(true));
        assert_eq!(action_label("Delete reply (⌘Enter)", "reply"),None);
        assert_eq!(action_label("Send (and delete)", "send"),None);
        assert_eq!(action_label("Send (⌘Enter and delete)", "send"),None);
    }

    #[test]
    fn composer_prefers_newly_enabled_submit_over_nearer_thread_reply() {
        let reply = |x, y| json!({"role":"AXButton","label":"Reply","x":x,"y":y});
        let before = json!({"controls":[reply(77,176),reply(77,349)]});
        let mut view = json!({"items":["field \"Add a reply… = \"You’re welcome!\"\" 350 213"],
            "controls":[reply(77,176),reply(77,349),reply(32,247)]});
        assert_eq!(submit_control(&before,&view,"reply","You’re welcome!"), Some(&view["controls"][2]));
        view["controls"][0] = reply(97,176);
        assert!(submit_control(&before,&view,"reply","You’re welcome!").is_none());
        view["controls"][0]["label"] = json!("Delete reply");
        assert_eq!(submit_control(&before,&view,"reply","You’re welcome!"), Some(&view["controls"][2]));
        view["controls"][2] = reply(32,580);
        view["controls"][0] = reply(77,176);
        assert!(submit_control(&before,&view,"reply","You’re welcome!").is_none());
    }

    #[test]
    fn missing_action_only_shortens_wait_after_a_visible_draft() {
        let mut view = json!({"items":["field \"Draft text\" 100 80"],
            "controls":[{"role":"AXButton","label":"Delete"}]});
        assert!(missing_submit(&view,"send","Draft text"));
        assert!(!missing_submit(&view,"send","Draft"));
        view["controls"][0]["label"] = json!("Send (⌘Return)");
        assert!(!missing_submit(&view,"send","Draft text"));
        view["controls"] = json!([]);
        assert!(!missing_submit(&view,"send","Draft text"));
    }

    #[test]
    fn submit_requires_a_named_action_beside_the_matching_draft() {
        let button = |label, y| json!({"role":"AXButton","label":label,"x":150,"y":y});
        let mut view = json!({"items":["field \"Draft text\" 100 80"],
            "controls":[button("Delete reply",80),button("Reply",500)]});
        assert_eq!(spotted(&view, "Reply 150 80"), None);
        assert_eq!(find(&view, "reply", None, "button"), Found::Control(1));
        assert!(submit_control(&Value::Null, &view, "reply", "Draft text").is_none());
        view["controls"][1] = button("12 replies. Reply",90);
        assert_eq!(submit_control(&Value::Null, &view, "reply", "Draft text"),Some(&view["controls"][1]));
        assert!(submit_control(&Value::Null, &view, "reply", "Other text").is_none());
        view["items"][0] = json!("field \"Reply = \"Draft text plus old words\"\" 100 80");
        assert!(submit_control(&Value::Null, &view, "reply", "Draft text").is_none());
        view["items"][0] = json!("field \"Reply = \"Draft text\"\" 100 80");
        assert!(submit_control(&Value::Null, &view, "reply", "Draft text").is_some());
        view["controls"][0] = button("Reply",91);
        assert!(submit_control(&Value::Null, &view, "reply", "Draft text").is_none());
        view["controls"] = json!([button("Delete reply",80)]);
        assert_eq!(find(&view, "reply", None, "button"),Found::Nothing);
        assert!(submit_control(&Value::Null, &view, "reply", "Draft text").is_none());
    }

    #[test]
    fn anchored_actions_stay_with_their_record_under_reordering() {
        for n in 0..2500 {
            let y = n % 450 + 50;
            let row = |s, dy| format!("text \"{s}\" 120 {}", y + dy);
            let button = |s, dy| json!({"label":s,"role":"AXButton","x":170,"y":y+dy});
            let mut view = json!({"items":[row("Original message",0),row("Unrelated message",120)],
                "controls":[button("Delete",40),button("Reply",160),button("Reply",40)]});
            let pick = |v:&Value| find(v,"reply",Some("original message"),"button");
            let offset = n%3;
            view["controls"].as_array_mut().unwrap().rotate_left(offset);
            assert_eq!(pick(&view),Found::Control(2-offset));
            view["controls"].as_array_mut().unwrap().remove(2-offset);
            assert_eq!(pick(&view),Found::Several);
            view["controls"] = json!([button("Reply",40),button("Reply",41+n%11)]);
            assert_eq!(pick(&view),Found::Several);
            view["controls"] = json!([button("Reply",40)]);
            view["items"][1] = json!(row("Original message",120));
            assert_eq!(pick(&view),Found::Several);
        }
    }

    #[test]
    fn duplicate_buttons_and_plain_text_require_disambiguation() {
        let view = json!({"controls":[
            {"label":"Approve payment","x":40,"y":80},
            {"label":"Approve payment","x":100,"y":80}
        ],"items":["heading \"Invoice\" 30 70","text \"Details\" 100 100","text \"Details\" 100 200"]});
        assert_eq!(find(&view, "approve payment", None, ""), Found::Several);
        assert_eq!(find(&view, "approve payment", Some("invoice"), ""), Found::Several);
        assert_eq!(find(&view, "details", None, ""), Found::Several);
        assert_eq!(spotted(&view, "Approve payment 70 80"), None);
        assert_eq!(spotted(&view, "Approve payment 40 80"), Some(0));
    }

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
    fn transient_notices_survive_without_fields_or_unrelated_old_text() {
        let old = json!({"items":["text \"One\" 1 1"]});
        let mut receipt = ScreenReceipt::new(&old);
        let flash = json!({"items":["text \"One\" 1 1","text \"Try again later\" 2 1","field \"private\" 4 4"]});
        receipt.observe(&flash);
        receipt.observe(&flash);
        receipt.observe(&old);
        receipt.observe(&json!({"sensitive":true,"items":["text \"private\" 2 1"]}));
        assert_eq!(receipt.appeared, ["Try again later"]);
    }

    #[test]
    fn a_page_title_cannot_override_the_actual_host() {
        let mut view = json!({"app":"Safari","title":"Docs","webHost":"docs.example.org",
            "items":["heading \"Guide\" 10 10", "text \"Intro\" 10 20","link \"Home\" 10 30"]});
        assert!(arrived("https://docs.example.org", &view));
        view["webHost"] = json!("docs.example.org.invalid");
        assert!(!arrived("https://docs.example.org", &view));
        view["title"] = json!("Home");
        view["webHost"] = json!("example.org");
        assert!(arrived("https://www.example.org/", &view));
        view["items"] = json!([]);
        assert!(!arrived("https://www.example.org/", &view));
    }

    #[test]
    fn duplicate_rows_keep_their_own_coordinates() {
        let items = (0..220).map(|i| format!("button \"Save\" {} {}", 10 + i % 4 * 20, i * 10)).collect::<Vec<_>>();
        let before = json!({"items":items});
        let mut after = before.clone();
        after["items"][5] = json!("button \"Save\" 32 52");
        assert_eq!(drift(&before, &after), (0,0));
        after["items"][5] = json!("button \"Save\" 32 54");
        after["items"][8] = json!("button \"Save\" 16 80");
        assert_eq!(drift(&before, &after), (1,1));
    }
    #[test]
    fn results_are_proven_from_the_screen_alone() {
        let view = |app: &str, title: &str, items: &[&str]| json!({"app":app,"title":title,"items":items,"controls":[]});
        let page = ["text \"One\" 5 10", "text \"Two\" 5 40", "link \"Three\" 5 70"];
        assert!(arrived("mail", &view("Mail", "Inbox", &[])));
        assert!(!arrived("notes", &view("Mail", "Inbox", &page)));
        assert!(arrived("https://x.com/home", &view("Google Chrome", "Home / X", &page)));
        assert!(arrived("https://twitter.com", &view("Google Chrome", "(1) Home / X", &page)));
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
    fn a_page_that_names_the_press_is_its_receipt() {
        let page = |items: &[&str]| json!({"title":"Shop","items":items});
        let before = page(&["button \"Add to Cart\" 5 5", "text \"Cart 0 items\" 9 9", "heading \"Hoodie\" 1 1"]);
        assert_eq!(announced("Add to Cart", &before, &page(&["heading \"Added to cart\" 5 5"])).as_deref(), Some("Added to cart"));
        assert_eq!(announced("Send (⌘Enter)", &before, &page(&["text \"Message sent\" 5 5"])), None);
        assert_eq!(announced("Send", &before, &page(&["text \"Message sent\" 5 5"])).as_deref(), Some("Message sent"));
        assert_eq!(announced("Delete", &before, &page(&["text \"Your post was deleted\" 5 5"])).as_deref(), Some("Your post was deleted"));
        assert_eq!(announced("Delete", &before, &page(&["heading \"Delete comment\" 5 5", "heading \"Delete post?\" 5 9"])), None);
        // A menu item, a question and an old line prove nothing.
        assert_eq!(announced("Delete", &before, &page(&["button \"Delete for everyone\" 5 5"])), None);
        assert_eq!(announced("Cart", &before, &page(&["text \"Cart 0 items\" 5 5"])), None);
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

/// Lists every browser tab, shows one (APP WINDOW_ID TAB_ID show), or closes many at once
/// (close TAB_ID...). JavaScript for Automation, so a browser that is not installed is skipped instead of
/// asked for. Whole lists are asked for in one go: one question per tab took seconds with many open.
/// Safari has no tab ids, so its place stands in.
const TABS: &str = r#"function run(a){var o=[],c=0,shut=a[0]=="close",ids=a.slice(1);for(var n of ["Google Chrome","Brave Browser","Microsoft Edge","Arc","Safari"]){var p;try{p=Application(n);if(!p.running())continue}catch(e){continue}var s=n=="Safari",w;try{w=p.windows();}catch(e){continue}for(var i=w.length-1;i>=0;i--){var t,u,k,d;try{t=w[i].tabs;u=t.url();k=s?t.name():t.title();d=s?u.map(function(x,j){return "s"+w[i].id()+"-"+(j+1)}):t.id()}catch(e){continue}if(a.length&&!shut){if(a[0]!=n)continue;for(var j=0;j<d.length;j++)if(String(d[j])==a[2]){if(s){w[i].currentTab=t[j]}else{w[i].activeTabIndex=j+1}w[i].index=1;p.activate();return "shown"}continue}if(shut){for(var j=d.length-1;j>=0;j--)if(ids.indexOf(String(d[j]))>=0){try{t[j].close();c++}catch(e){}}continue}var id=w[i].id(),r=[];for(var j=0;j<u.length;j++)r.push([n,i+1,j+1,String(k[j]).replace(/[\t\n]/g," "),u[j],id,d[j]].join("\t"));o=r.concat(o)}}if(shut)return "closed "+c;if(a.length)throw "that tab is gone";return o.join("\n")}"#;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tab { pub app: String, pub window: usize, pub tab: usize, pub title: String, pub url: String, window_id: String, pub id: String }

impl Tab {
    fn parse(line: &str) -> Option<Tab> {
        let mut part = line.split('\t');
        Some(Tab { app: part.next()?.into(), window: part.next()?.parse().ok()?, tab: part.next()?.parse().ok()?, title: part.next()?.into(), url: part.next()?.into(), window_id: part.next().unwrap_or_default().into(), id: part.next().unwrap_or_default().into() })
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

fn quote(s: &str) -> String { format!("'{}'", s.replace('\'', "'\\''")) }

/// `tap` as the planner writes it: X Y, then what to type or press there, with commas between.
pub(super) fn taps_of(text: &str) -> Result<Vec<(f64, f64, String)>> {
    text.split([',', '|', ';']).map(str::trim).filter(|p| !p.is_empty()).map(|part| {
        let mut words = part.splitn(3, char::is_whitespace).map(str::trim);
        let mut number = || words.next().and_then(|w| w.parse::<f64>().ok()).filter(|n| n.is_finite());
        let (x, y) = number().zip(number()).ok_or(format!("{part}: write tap X Y, X Y 5, X Y"))?;
        Ok((x, y, words.next().unwrap_or_default().trim_matches('"').to_owned()))
    }).collect()
}
/// `grid X Y X Y ROW/ROW`: the middle of the first and of the last cell, then every row. A dot is left alone.
pub(super) fn grid_of(at: &[f64], text: &str) -> Result<Vec<(f64, f64, String)>> {
    let rows: Vec<Vec<String>> = text.split(['/', '\n']).map(str::trim).filter(|r| !r.is_empty())
        .map(|r| if r.contains([' ', ',']) { r.split([' ', ',']).filter(|c| !c.is_empty()).map(String::from).collect() } else { r.chars().map(String::from).collect() }).collect();
    let wide = rows.first().map_or(0, Vec::len);
    if rows.len() < 2 || wide < 2 || rows.iter().any(|r| r.len() != wide) { return Err(format!("every row needs the same number of cells, a dot for one to leave: {} rows of {:?}", rows.len(), rows.iter().map(Vec::len).collect::<Vec<_>>())); }
    let step = ((at[2] - at[0]) / (wide - 1) as f64, (at[3] - at[1]) / (rows.len() - 1) as f64);
    Ok(rows.iter().enumerate().flat_map(|(r, row)| row.iter().enumerate().filter(|(_, c)| !matches!(c.as_str(), "." | "_" | "0" | "-"))
        .map(move |(c, v)| ((at[0] + step.0 * c as f64).round(), (at[1] + step.1 * r as f64).round(), v.clone()))).collect())
}
/// Solves nine rows of nine, a dot or 0 for an empty cell. The fullest cell first, so it takes no time.
fn solve(cells: &mut [u8; 81]) -> bool {
    let free = |cells: &[u8; 81], n: usize| (1..=9u8).filter(|v| !(0..9).any(|k| cells[n / 9 * 9 + k] == *v || cells[k * 9 + n % 9] == *v || cells[n / 27 * 27 + n % 9 / 3 * 3 + k / 3 * 9 + k % 3] == *v)).collect::<Vec<_>>();
    let Some((n, values)) = (0..81).filter(|n| cells[*n] == 0).map(|n| (n, free(cells, n))).min_by_key(|c| c.1.len()) else { return true };
    for v in values { cells[n] = v; if solve(cells) { return true; } }
    cells[n] = 0;
    false
}
/// What goes where in a Sudoku: the empty cells only. From the fields on screen, or `X Y X Y ROW/ROW` for a picture.
pub(super) fn sudoku_of(text: &str, items: &Value) -> Result<Vec<(f64, f64, String)>> {
    let words: Vec<&str> = text.split([' ', ',']).filter(|w| !w.is_empty()).collect();
    let mut at: Vec<f64> = words.iter().take(4).map_while(|w| w.parse().ok()).collect();
    let mut rows = if at.len() == 4 { words[4..].join("/") } else { String::new() };
    if let Some((board, _)) = board(&items["items"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>()).unwrap_or_default()).filter(|b| b.0.starts_with("Board of 9 rows and 9 columns")) {
        // The fields on screen are always right. Numbers copied by hand are not.
        let (head, body) = board.split_once(":\n").ok_or("no board")?;
        at = head.split([' ', ',']).filter_map(|w| w.parse().ok()).skip(2).collect();
        rows = body.replace('\n', "/");
    }
    let digits: Vec<u8> = rows.chars().filter(|c| c.is_ascii_digit() || *c == '.').map(|c| c.to_digit(10).unwrap_or(0) as u8).collect();
    let mut cells: [u8; 81] = digits.try_into().map_err(|d: Vec<u8>| format!("no Sudoku of fields is in view. Look at the picture, then write sudoku X Y X Y and nine rows of nine with / between, a dot for an empty cell. There were {} cells", d.len()))?;
    if at.len() != 4 { return Err("write sudoku X Y X Y first: the middle of the top left and of the bottom right cell".into()); }
    let given = cells;
    for n in 0..81 { if given[n] != 0 { cells[n] = 0; let twice = (0..81).any(|m| m != n && given[m] == given[n] && (m / 9 == n / 9 || m % 9 == n % 9 || (m / 27, m % 9 / 3) == (n / 27, n % 9 / 3))); cells[n] = given[n]; if twice { return Err(format!("{} stands twice in one row, column or box near row {}, column {}. A number was misread or typed wrong: correct it first", given[n], n / 9 + 1, n % 9 + 1)); } } }
    if !solve(&mut cells) { return Err("that board has no solution, so a number in it is wrong. Look at it again".into()); }
    Ok((0..81).filter(|n| given[*n] == 0).map(|n| ((at[0] + (at[2] - at[0]) / 8. * (n % 9) as f64).round(), (at[1] + (at[3] - at[1]) / 8. * (n / 9) as f64).round(), cells[n].to_string())).collect())
}
/// A board of small boxes, like a Sudoku, as rows of its values instead of one line for every box.
/// Returns the text and which items it stands for.
pub(super) fn board(items: &[&str]) -> Option<(String, std::collections::HashSet<usize>)> {
    let boxes: Vec<(usize, String, i64, i64)> = items.iter().enumerate().filter_map(|(n, item)| {
        let body = item.strip_prefix("field \"")?;
        let (body, y) = body.rsplit_once(' ')?;
        let (body, x) = body.rsplit_once(' ')?;
        let value = body.rsplit_once(" = \"")?.1.trim_end_matches('"');
        (value.chars().count() <= 2).then(|| (n, value.to_owned(), x.parse().unwrap_or(-1), y.parse().unwrap_or(-1)))
    }).collect();
    // An empty search field is no cell: a cell has others beside it and under it.
    let boxes: Vec<_> = boxes.iter().filter(|b| boxes.iter().filter(|o| (o.3 - b.3).abs() <= 6).count() > 2 && boxes.iter().filter(|o| (o.2 - b.2).abs() <= 6).count() > 2).cloned().collect();
    let lines = |mut all: Vec<i64>| { all.sort(); all.dedup_by(|a, b| (*a - *b).abs() <= 6); all };
    let (xs, ys) = (lines(boxes.iter().map(|b| b.2).collect()), lines(boxes.iter().map(|b| b.3).collect()));
    if xs.len() < 3 || ys.len() < 3 || xs.len() * ys.len() != boxes.len() { return None; }
    let at = |x: i64, y: i64| boxes.iter().find(|b| (b.2 - x).abs() <= 6 && (b.3 - y).abs() <= 6).map(|b| if b.1.is_empty() { ".".to_owned() } else { b.1.clone() });
    let apart = boxes.iter().any(|b| b.1.chars().count() > 1);
    let mut rows = vec![];
    for y in &ys { rows.push(xs.iter().map(|x| at(*x, *y)).collect::<Option<Vec<_>>>()?.join(if apart { " " } else { "" })); }
    Some((format!("Board of {} rows and {} columns of boxes, a dot is empty. First cell at {} {}, last cell at {} {}:\n{}", ys.len(), xs.len(), xs[0], ys[0], xs[xs.len() - 1], ys[ys.len() - 1], rows.join("\n")),
        boxes.iter().map(|b| b.0).collect()))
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
    fn a_name_with_its_place_means_that_one() {
        let view = json!({"controls":[{"label":"More","x":234,"y":175},{"label":"More","x":234,"y":284},{"label":"Delete","x":234,"y":290}]});
        assert_eq!(spotted(&view, "More 234 284"), Some(1));
        assert_eq!(spotted(&view, "More near 234 170"), Some(0));
        assert_eq!(spotted(&view, "More 600 600"), None);
        assert_eq!(spotted(&view, "More near See you at six"), None);
    }
    #[test]
    fn a_filled_in_address_is_a_draft_and_this_one_is_the_middle_one() {
        assert!(draft("https://mail.google.com/mail/?view=cm&to=sam@example.com&su=Late&body=Hi"));
        assert!(!draft("https://www.youtube.com/results?search_query=egg"));
        let view = json!({"title":"Home","items":["text \"Cheap hosting, 80% off today only\" 520 126", "text \"I spent 14 months drawing every bird\" 520 360", "button \"12 Replies. Reply\" 246 390", "checkbox \"Bookmark (unchecked)\" 386 390", "text \"Tom Reed\" 250 400", "text \"hot take: tabs are better than spaces\" 520 650"]});
        assert_eq!(middle(&view).unwrap(), ("I spent 14 months drawing every bird".into(), "Reply, Bookmark".into()));
    }
    #[test]
    fn words_from_two_lines_find_their_post() {
        let feed = vec!["Maya Chen", "@mayac", "Coffee machine broke again, send help", "Ravi Patel", "@ravip", "We just landed a probe on an asteroid and the first picture is unreal", "Ines"];
        assert!(anchor("ravi patel asteroid probe", &[feed.clone()]).unwrap().contains("asteroid"));
        assert_eq!(anchor("maya coffee machine", &[feed.clone()]).unwrap(), "coffee machine broke again send help");
        assert_eq!(anchor("green lamp", &[feed.clone()]), None);
        // Two posts that fit equally well: never a guess.
        assert_eq!(anchor("broken probe", &[vec!["probe broken here", "a", "b", "c", "d", "e", "broken probe there"]]), None);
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
    }
    #[test]
    fn a_sudoku_is_read_as_rows_and_filled_in_one_go() {
        let mut items: Vec<String> = vec!["button \"New game\" 10 10".into()];
        for r in 0..9 { for c in 0..9 { items.push(format!("field \" = \"{}\"\" {} {}", if (r + c) % 4 == 0 { ((r * 3 + c) % 9 + 1).to_string() } else { String::new() }, 100 + c * 40, 200 + r * 40)); } }
        let (text, gone) = board(&items.iter().map(String::as_str).collect::<Vec<_>>()).unwrap();
        assert_eq!(gone.len(), 81);
        assert!(text.contains("9 rows and 9 columns") && text.contains("First cell at 100 200, last cell at 420 520:\n1...5...9\n"), "{text}");
        // The puzzle the web copy shows, as fields and as a picture that was read.
        let puzzle = "530070000/600195000/098000060/800060003/400803001/700020006/060000280/000419005/000080079";
        let fields: Vec<String> = puzzle.split('/').enumerate().flat_map(|(r, row)| row.chars().enumerate().map(move |(c, v)| format!("field \" = \"{}\"\" {} {}", if v == '0' { String::new() } else { v.to_string() }, 100 + c * 40, 200 + r * 40)).collect::<Vec<_>>()).collect();
        let solved = sudoku_of("", &json!({"items": fields})).unwrap();
        assert_eq!((solved.len(), &solved[0]), (51, &(180., 200., "4".to_owned())));
        assert_eq!(solved, sudoku_of(&format!("100 200 420 520 {}", puzzle.replace('0', ".")), &json!({})).unwrap());
        assert!(sudoku_of(&format!("100 200 420 520 {}", puzzle.replacen('0', "5", 1)), &json!({})).unwrap_err().contains("twice"));
        assert!(sudoku_of("", &json!({"items": ["button \"Play\" 1 1"]})).is_err());
        let fill = grid_of(&[100., 200., 420., 520.], ".2......./...4...../........./........./........./........./........./........./........7").unwrap();
        assert_eq!(fill, vec![(140., 200., "2".to_owned()), (220., 240., "4".into()), (420., 520., "7".into())]);
        assert!(grid_of(&[0., 0., 9., 9.], "12/1").is_err());
        assert_eq!(taps_of("100 200 5, 140 200, 300 40 return").unwrap()[2], (300., 40., "return".into()));
        assert!(taps_of("e2 e4").is_err());
        assert!(board(&["field \"Name = \"\"\" 10 10", "field \"Mail = \"\"\" 10 50"]).is_none());
    }
}

/// The file the last shot or film made, for a bare attach in the same reply.
static LAST: Mutex<String> = Mutex::new(String::new());

/// A new file on the Desktop, named like macOS names its own.
fn desktop(kind: &str, extension: &str) -> String {
    // The same home the shell works in, which test runs point at a throwaway folder.
    let home = std::env::var("FLASH_SHELL_HOME").or_else(|_| std::env::var("HOME")).unwrap_or_default();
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

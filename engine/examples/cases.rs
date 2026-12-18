//! Every line of docs/use-cases.csv through the real engine and the real planner, on a pretend Mac.
//! Nothing here touches the real screen, apps, files or network, except the planner itself.
//! `FLASH_SHELL=tests/cases/shell cases WORLDS.json CASES.tsv OUT.jsonl`
use flash_engine::{runtime::{Host, Runtime}, Result};
use serde_json::{json, Value};
use std::{collections::HashMap, io::Write, sync::{mpsc, Arc, Mutex}, time::{Duration, Instant}};

#[derive(Default)]
struct Mac {
    app: String,
    title: String,
    window: u64,
    items: Vec<Value>,
    focus: Option<String>,
    /// Each listed control's row, so a field and a button of one name stay two controls.
    keys: HashMap<String, (String, String)>,
    made: u64,
    tick: u64,
    top: i64,
    /// Everything in the field is selected, so typing replaces it.
    all: bool,
    /// The world of every domain, for pages that belong to one.
    worlds: Value,
    log: Vec<(Instant, String)>,
}
/// As native/Hands.swift cuts a long field.
fn ends(value: &str) -> String {
    let c: Vec<char> = value.chars().collect();
    if c.len() <= 110 { value.into() } else { format!("{} … {}", c[..40].iter().collect::<String>(), c[c.len() - 64..].iter().collect::<String>()) }
}
/// Buttons that show what they did by their name.
const TURNS: &[(&str, &str)] = &[("Bookmark", "Bookmarked"), ("Mute", "Unmute"), ("Pause", "Play"), ("Play", "Pause"), ("Like", "Liked"), ("Star", "Starred"),
    ("Save to Watch later", "Saved to Watch later"), ("Mute conversation", "Unmute conversation"), ("Subtitles/closed captions", "Subtitles/closed captions on"),
    ("Mute microphone", "Unmute microphone"), ("Stop video", "Start video"), ("Stop sharing", "Share screen again"), ("Sidebar", "Show sidebar"), ("Grid", "Show grid"), ("Freeze", "Unfreeze"), ("Filter", "Remove filter")];
/// What opens under a button, as in the real apps. Not what a case expects: every menu shows all its entries.
const MENUS: &[(&str, &str, &[&str])] = &[
    ("Docs", "Insert", &["Image", "Table", "Table of contents", "Footnote", "Page numbers", "Comment on selection", "Link"]),
    ("Docs", "Format", &["Bold", "Heading 1", "Heading 2", "Normal text", "Bulleted list", "Numbered list"]),
    ("Docs", "File", &["Rename", "Download as PDF", "Print", "Version history"]),
    ("Docs", "Version history", &["Today, 09:10 (current)", "Yesterday, 18:30: introduction was two lines shorter", "Restore this version"]),
    ("Docs", "Table", &["2 by 2", "3 by 3", "4 by 4"]),
    ("Gmail", "Attach files", &["Plan.pdf", "budget-2026.xlsx", "report copy.docx"]),
    ("Sheets", "File", &["Rename", "Comma separated values (.csv)", "Print"]),
    ("Sheets", "Sort", &["Sort A to Z", "Sort Z to A"]),
    ("Sheets", "Insert chart", &["Line chart", "Bar chart", "Pie chart"]),
    ("Sheets", "Filter", &["active", "inactive", "Clear"]),
    ("Documents", "Sort", &["Name", "Size", "Date Modified", "Kind"]),
    ("YouTube", "Settings", &["Playback speed", "Quality", "Subtitles"]),
    ("YouTube", "Playback speed", &["Normal", "1.25", "1.5", "2"]),
    ("Gmail", "Snooze", &["Later today", "Tomorrow", "Monday, 08:00"]),
    ("Gmail", "More options", &["Plain text mode", "Print", "Check spelling"]),
    ("Gmail", "Labels", &["Invoices", "Newsletters", "Create new label"]),
    ("GitHub", "Reviewers", &["mira", "lee-park"]),
    ("GitHub", "Assignees", &["mira", "lee-park", "Assign yourself"]),
    ("GitHub", "Review changes", &["Comment", "Approve", "Submit review"]),
    ("Figma", "Export", &["PNG", "SVG", "PDF"]),
    ("Figma", "Crop", &["Square 1:1", "16:9", "Free"]),
];
/// Pages behind a link or an address.
const PAGES: &[(&str, &[&str])] = &[
    ("Sent", &["To Maya Chen: Project update, sent today 09:12", "To Lee Park: Contract, sent yesterday"]),
    ("Drafts", &["To Maya Chen: Project update"]),
    ("Pull requests", &["#42 Streaming voice input, open, by mira, review required", "#40 Faster start, open, by lee-park"]),
    ("Issues", &["#17 Pill flickers, label bug, opened today", "#12 Add a light theme, label idea, opened last week"]),
    ("Actions", &["Build on windows: failed 2 hours ago, missing dependency cmake", "Build on macOS: passed"]),
    ("Releases", &["v0.1.0 Latest. ask now takes several pictures, which breaks old callers"]),
    ("Compare", &["main ... streaming: 4 commits, 3 files changed", "agent.rs +120 -14", "brain.rs +33 -2"]),
    ("Notifications", &["Lee Park mentioned you: great launch notes", "Mira liked your post"]),
];
impl Mac {
    fn load(&mut self, w: &Value) {
        self.app = w["app"].as_str().unwrap().into();
        self.title = w["title"].as_str().unwrap().into();
        self.items = w["items"].as_array().unwrap().iter().map(|i| i.clone()).collect();
        self.window += 1;
        self.focus = None;
        self.top = 0;
        self.log.clear();
    }
    fn did(&mut self, what: String) {
        self.tick += 1;
        self.log.push((Instant::now(), what));
    }
    fn page(&mut self, title: &str, rows: &[&str]) {
        self.title = title.into();
        let bars: Vec<Value> = self.items.iter().filter(|i| i[1] == "Address and search bar" || i[1] == "Back").cloned().collect();
        self.items = bars;
        self.items.push(json!(["heading", title]));
        self.items.extend(rows.iter().map(|r| json!(["text", r])));
    }
    fn rows(&self) -> Vec<(String, String, String, i64, i64)> {
        self.items.iter().enumerate().map(|(n, i)| {
            (i[0].as_str().unwrap().into(), i[1].as_str().unwrap().into(), i[2].as_str().unwrap_or_default().into(), 300 + (n as i64 % 2) * 400, 60 + n as i64 * 26 - self.top)
        }).filter(|r| r.4 > 0).collect()
    }
    fn read(&mut self) -> Value {
        let mut controls = vec![];
        let items: Vec<String> = self.rows().into_iter().map(|(kind, name, value, x, y)| {
            let role = match kind.as_str() { "button" => "AXButton", "link" => "AXLink", "field" => "AXTextField", "checkbox" => "AXCheckBox", "menu" => "AXPopUpButton", _ => "" };
            if !role.is_empty() {
                self.made += 1;
                let key = format!("k{}", self.made);
                self.keys.insert(key.clone(), (kind.clone(), name.clone()));
                controls.push(json!({"app":self.app,"key":key,"role":role,"label":name,"field":kind == "field","x":x,"y":y}));
            }
            if kind == "field" { format!("field \"{name} = \"{}\"\" {x} {y}", ends(&value)) } else { format!("{kind} \"{name}\" {x} {y}") }
        }).collect();
        json!({"pid":7,"window":self.window,"app":self.app,"title":self.title,"time":"Fri 18 Dec 09:40","pointer":[310,64],"motion":{"major":0,"tick":self.tick},"complete":true,"items":items,"controls":controls})
    }
    fn press_kind(&mut self, kind: &str, name: &str) {
        self.did(format!("press {name}"));
        self.all = false;
        if (self.title.contains("Gmail") || self.title.contains("Messages")) && self.items.iter().any(|i| i[1] == name && i[0] == "text") {
            self.page(&format!("{name} - opened"), &[&format!("Whole message. {name}"), "Received today at 09:12"]);
            for b in ["Reply", "Star", "Archive", "Snooze", "Delete", "Mark as unread"] { self.items.push(json!(["button", b])); }
            return;
        }
        let Some(n) = self.items.iter().position(|i| i[1] == name && i[0] != "text" && i[0] == kind) else { return self.select(name) };
        if self.items[n][0] == "row" { return self.select(name); }
        if let Some((_, _, entries)) = MENUS.iter().find(|m| m.1 == name && self.title.contains(m.0)) {
            for e in *entries { if !self.items.iter().any(|i| i[1] == *e) { self.items.push(json!(["button", e])); } }
            return;
        }
        match self.items[n][0].as_str().unwrap() {
            "field" => self.focus = Some(name.into()),
            "checkbox" => {
                let now = if let Some(off) = name.strip_suffix(" (checked)") { off.to_owned() } else { format!("{name} (checked)") };
                self.items[n][1] = json!(now);
            }
            "button" => {
                if let Some((_, new)) = TURNS.iter().find(|t| t.0 == name) { self.items[n][1] = json!(new); }
                else if name.starts_with("Remove ") { self.items.remove(n); }
                else if name == "Delete" && self.remove() {}
                // Back to the list without that mail.
                else if matches!(name, "Archive" | "Monday, 08:00" | "Tomorrow" | "Later today") && self.title.ends_with(" - opened") {
                    let gone = self.title.trim_end_matches(" - opened").to_owned();
                    let home = self.worlds["Email triage"].clone();
                    self.title = home["title"].as_str().unwrap().into();
                    self.items = home["items"].as_array().unwrap().iter().filter(|i| i[1] != gone.as_str()).cloned().collect();
                    self.items.push(json!(["text", format!("{} {}", if name == "Archive" { "Conversation archived:" } else { "Snoozed until" }, if name == "Archive" { &gone } else { name })]));
                }
                else if name == "Create" {
                    let label = self.items.iter().find(|i| i[1] == "New label name").map(|i| i[2].as_str().unwrap_or_default().to_owned()).unwrap_or_default();
                    self.items.retain(|i| i[1] != "New label name" && i[1] != "Create");
                    self.items.push(json!(["link", label]));
                }
                else if name == "Resolve" { self.items.retain(|i| !i[1].as_str().unwrap().starts_with("Comment by you")); self.items.remove(n); }
                else if name == "Join call" { self.page("In call: Team sync", &["3 people are here"]); for b in ["Leave", "Mute microphone"] { self.items.push(json!(["button", b])); } }
                else if name == "Add video call" { self.items[n][1] = json!("Remove video call"); self.items.push(json!(["text", "Team sync: meet.example.com/abc-defg"])); }
                else if name == "Create new label" { self.items.push(json!(["field", "New label name", ""])); self.items.push(json!(["button", "Create"])); self.focus = Some("New label name".into()); }
                else if name == "Switch account" { self.swap("Signed in as sam@example.com, other account work@example.com", "Signed in as work@example.com, other account sam@example.com"); }
                else if name == "Try again" { self.swap("Error: the search timed out", "Two results found"); }
                else if name == "Send" { self.page("Message sent", &["Your message was sent", "Undo"]); }
                else if name == "Share" || name == "New Event" || name == "New issue" || name == "Invite people" || name == "Schedule send" {
                    self.items.push(json!(["heading", format!("{name} panel")]));
                    for f in if name == "New Event" { &["Title", "Starts", "Ends", "People", "Details"][..] } else { &["Title", "People", "Details"][..] } { self.items.push(json!(["field", f, ""])); }
                    for b in ["View only link", "Monday morning", "Done"] { self.items.push(json!(["button", b])); }
                }
                else { self.items.push(json!(["text", format!("{name}: finished")])); }
            }
            _ if PAGES.iter().any(|p| p.0 == name) => { let rows = PAGES.iter().find(|p| p.0 == name).unwrap().1; let title = format!("{name} - {}", self.title); self.page(&title, rows); self.linked(name) }
            _ if name.contains('#') && self.title.contains("GitHub") => {
                self.page(&format!("{name} - GitHub"), &["Opened by mira", "Changed agent.rs and brain.rs", "Build on windows failed, missing dependency cmake"]);
                for b in ["Reviewers", "Assignees", "Labels", "Review changes", "Comment"] { self.items.push(json!(["button", b])); }
                self.items.push(json!(["field", "Add a comment", ""]));
            }
            _ => self.page(&name.to_owned(), &["First part of the page. It opened without an error", "Second part: dates, names and numbers are here", "Third part"]),
        }
    }
    /// Rows of a GitHub list open their own page.
    fn linked(&mut self, name: &str) {
        if !matches!(name, "Pull requests" | "Issues" | "Actions") { return; }
        for i in &mut self.items { if i[0] == "text" { i[0] = json!("link"); } }
        self.items.push(json!(["button", if name == "Issues" { "New issue" } else { "New pull request" }]));
    }
    fn swap(&mut self, old: &str, new: &str) {
        for i in &mut self.items { if i[1] == old { i[1] = json!(new); } }
    }
    /// A click on a line of a list selects it.
    fn select(&mut self, name: &str) {
        // An event opens with its times.
        if self.app == "Calendar" && name.contains(':') && !self.items.iter().any(|i| i[1] == "Starts") {
            let at = name.split(' ').next().unwrap_or_default().to_owned();
            self.items.extend([json!(["field", "Starts", at]), json!(["field", "Ends", ""]), json!(["field", "Invitees", ""]), json!(["button", "Done"])]);
        }
        for i in &mut self.items {
            let label = i[1].as_str().unwrap().trim_end_matches(" (selected)").to_owned();
            i[1] = json!(if label == name.trim_end_matches(" (selected)") { format!("{label} (selected)") } else { label });
        }
    }
    fn remove(&mut self) -> bool {
        let before = self.items.len();
        self.items.retain(|i| !i[1].as_str().unwrap().ends_with(" (selected)"));
        self.items.len() < before
    }
    fn open(&mut self, target: &str) {
        self.did(format!("open {target}"));
        self.window += 1;
        self.focus = None;
        self.top = 0;
        let t = target.to_lowercase();
        if t.contains("://") || t.contains('.') || t == "mail" {
            self.app = "Google Chrome".into();
            let known = if t.contains("mail.google") || t == "mail" { "Email triage" } else if t.contains("x.com/messages") { "Social messages" } else if t.contains("docs.google") { "Documents" } else if t.contains("calendar.google") { "Calendar and meetings" } else { "" };
            if let Some(items) = self.worlds[known]["items"].as_array() {
                self.title = self.worlds[known]["title"].as_str().unwrap().into();
                if known.starts_with("Calendar") { self.title = format!("Google Calendar - {}", self.title); }
                self.items = items.clone();
                return;
            }
            let page = match () {
                _ if t.contains("x.com/notifications") => "Notifications",
                _ if !t.contains("github.com") || t.contains("search") => "",
                _ if t.contains("/pulls") => "Pull requests", _ if t.contains("/issues") => "Issues", _ if t.contains("/actions") => "Actions",
                _ if t.contains("/releases") => "Releases", _ if t.contains("/compare") => "Compare", _ => "",
            };
            if let Some((name, rows)) = PAGES.iter().find(|p| p.0 == page) { self.page(&format!("{name} - {t} - GitHub"), rows); self.linked(name); return; }
            // The pane a settings address names, with the switches it has on a Mac.
            if t.starts_with("x-apple.systempreferences") {
                self.app = "System Settings".into();
                let display = t.contains("access");
                self.page(if display { "Accessibility" } else { "Settings" }, &[]);
                for s in if display { &["Reduce motion", "Increase contrast", "Reduce transparency"][..] } else { &["Allow"][..] } { self.items.push(json!(["checkbox", s])); }
                return;
            }
            let words = t.split(['=', '#']).next_back().unwrap_or_default().rsplit('/').next().unwrap_or_default().replace(['+', '-'], " ").replace("%20", " ");
            let host = t.split("://").last().unwrap().split('/').next().unwrap().trim_start_matches("www.").to_owned();
            let site = match host.as_str() { "x.com" | "twitter.com" => "X", "mail.google.com" => "Inbox - Gmail", "calendar.google.com" => "Google Calendar", h => h }.to_owned();
            self.page(&format!("{words} - {site}"), &[]);
            self.items.insert(0, json!(["field", "Search", ""]));
            // What these sites list. The words looked up are in the names, as on the real ones.
            let about = if words.is_empty() { "audio" } else { &words };
            let rows: Vec<String> = match host.as_str() {
                "github.com" => vec![format!("mira/{0}-kit: A small {0} library, Rust, 2.1k stars, updated yesterday", about.replace(' ', "-")), format!("lee-park/open-{0}: {0} for teams, TypeScript, 840 stars, updated in May", about.replace(' ', "-"))],
                "youtube.com" => vec![format!("{about} explained, 12 min, 1.2M views"), format!("{about} live session, 48 min, 310K views"), format!("Best of {about}, 1 hour, 95K views")],
                "x.com" | "twitter.com" => vec!["Mira: New painting finished, 120 likes".into(), "Lee Park: launch notes are out, 64 likes".into()],
                _ => vec![],
            };
            let listed = !rows.is_empty();
            for r in rows { self.items.push(json!(["link", r])); }
            for n in if listed { &[][..] } else { &["First", "Second", "Third", "Fourth"][..] } { self.items.push(json!(["link", format!("{n} result about {}", if words.is_empty() { &site } else { &words })])); }
            for b in ["Bookmark near nothing", "Compose", "New"] { self.items.push(json!(["button", b])); }
            self.items.push(json!(["text", "Official page, updated 12 March 2026"]));
        } else {
            self.app = match t.as_str() { "chrome" => "Google Chrome".into(), _ => { let mut c = target.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) } };
            let title = self.app.clone();
            self.page(&title, &["Ready"]);
            for b in ["New", "Search"] { self.items.push(json!(["button", b])); }
            self.items.push(json!(["field", "Main text", ""]));
            self.focus = Some("Main text".into());
        }
    }
    fn type_(&mut self, text: &str) {
        self.did(format!("type {text}"));
        let name = self.focus.clone().or_else(|| self.items.iter().find(|i| i[0] == "field" && i[1] != "Address and search bar").map(|i| i[1].as_str().unwrap().to_owned()));
        let Some(name) = name else { return };
        for (i, part) in text.split('\t').enumerate() {
            if i > 0 { self.tab(); }
            let name = self.focus.clone().unwrap_or(name.clone());
            if let Some(field) = self.items.iter_mut().find(|f| f[0] == "field" && f[1] == name.as_str()) {
                let before = if std::mem::take(&mut self.all) { "" } else { field[2].as_str().unwrap_or_default() };
                field[2] = json!(format!("{before}{part}").trim_end());
            }
            if part.ends_with('\n') { self.enter(); }
        }
    }
    fn tab(&mut self) {
        let fields: Vec<String> = self.items.iter().filter(|i| i[0] == "field").map(|i| i[1].as_str().unwrap().to_owned()).collect();
        let at = self.focus.as_ref().and_then(|f| fields.iter().position(|x| x == f)).map_or(0, |n| (n + 1) % fields.len().max(1));
        self.focus = fields.get(at).cloned();
    }
    fn enter(&mut self) {
        let Some(field) = self.focus.clone().filter(|f| f.contains("earch") || f.contains("Find") || f.contains("jump")) else { return };
        let words = self.items.iter().find(|i| i[1] == field.as_str()).map(|i| i[2].as_str().unwrap_or_default().trim().to_owned()).unwrap_or_default();
        self.page(&format!("{words} - results"), &[&format!("Match one: {words}"), &format!("Match two: {words}"), "Two results"]);
        self.items.push(json!(["link", format!("Open {words}")]));
    }
    fn key(&mut self, combo: &str) {
        self.did(format!("key {combo}"));
        let k = combo.to_lowercase().replace("command", "cmd").replace(' ', "");
        match k.as_str() {
            "tab" => self.tab(),
            "return" | "enter" => self.enter(),
            "cmd+a" => self.all = true,
            // Figma's text tool starts a new text layer.
            "t" if self.app == "Figma" => { self.items.push(json!(["field", "New text layer", ""])); self.focus = Some("New text layer".into()); }
            "cmd+delete" | "cmd+backspace" => { self.remove(); }
            "delete" | "backspace" if self.all => self.type_(""),
            "cmd+f" => { self.items.push(json!(["field", "Find in page", ""])); self.focus = Some("Find in page".into()); }
            "cmd+l" => self.focus = Some("Address and search bar".into()),
            "cmd+n" | "cmd+t" => { self.window += (k == "cmd+n") as u64; self.page("New", &["Empty"]); self.items.push(json!(["field", "Main text", ""])); self.focus = Some("Main text".into()); }
            _ => self.items.push(json!(["text", format!("{combo} worked")])),
        }
    }
}
struct Desk(Mutex<Mac>, Mutex<mpsc::Sender<Value>>);
impl Host for Desk {
    fn pcm(&self, _: &[f32]) -> f64 { 0. }
    fn emit(&self, v: Value) {
        let _ = self.1.lock().unwrap().send(v);
    }
    fn native(&self, c: Value) -> Result<Value> {
        // A slow scroll takes its time, as on a real screen.
        if c["cmd"] == "scroll_slice" { std::thread::sleep(Duration::from_secs_f64(c["seconds"].as_f64().unwrap())); }
        let mut mac = self.0.lock().unwrap();
        let text = c["text"].as_str().unwrap_or_default().to_owned();
        let near = |mac: &Mac, at: &Value| mac.rows().into_iter().find(|r| (r.3 as f64 - at[0].as_f64().unwrap_or(-99.)).abs() < 150. && (r.4 as f64 - at[1].as_f64().unwrap_or(-99.)).abs() < 13.);
        Ok(match c["cmd"].as_str().unwrap() {
            "permissions" => json!({"access":true,"screen":true}),
            "read" => mac.read(),
            "look" => json!({}),
            "motion" => json!({"major":0,"tick":mac.tick}),
            "reaction" => json!({"changed":mac.tick > c["tick"].as_u64().unwrap_or(0)}),
            "front_window" => json!([7, mac.window]),
            "clock" => json!(9 * 3600 + 40 * 60),
            "choose" => json!(std::env::var("FLASH_SHELL_HOME").unwrap() + "/project"),
            "input" => { mac.did(format!("input {}", c["kind"])); json!({"name":if c["kind"] == "built-in" { "MacBook Microphone" } else { "Sam's Headset" }}) }
            "installed" => {
                const APPS: [&str; 21] = ["google chrome", "safari", "finder", "calendar", "terminal", "notes", "messages", "music", "calculator", "system settings", "mail", "reminders",
                    "textedit", "slack", "figma", "spotify", "preview", "photos", "maps", "facetime", "quicktime player"];
                let name = c["name"].as_str().unwrap_or("?").to_lowercase();
                json!(APPS.iter().any(|a| a.ends_with(&name)))
            }
            "spot" if c["at"].as_array().is_none_or(Vec::is_empty) => match mac.focus.clone().or_else(|| (mac.app == "TextEdit" || mac.app == "Notes").then(|| "Text body".into())) {
                Some(f) => json!({"app":mac.app,"window":mac.title,"role":"AXTextField","label":f}),
                None => json!({"app":mac.app,"window":mac.title}),
            },
            "spot" => near(&mac, &c["at"]).map_or(json!({"app":mac.app}), |r| json!({"app":mac.app,"role":if r.0 == "button" { "AXButton" } else { "AXStaticText" },"label":r.1})),
            "scroll_here" => { mac.did(format!("scroll {}", c["lines"])); mac.top = (mac.top - c["lines"].as_i64().unwrap_or(0) * 4).clamp(0, 60); json!({"sent":true}) }
            "scroll_slice" => { mac.tick += 1; mac.log.push((Instant::now(), "slice".into())); json!({"anchor":[600,300,0,0,1200,800]}) }
            "navigate" => { mac.key(c["key"].as_str().unwrap()); json!({"sent":true}) }
            "arrange" => { let p = c["place"].as_str().unwrap().to_owned(); mac.did(format!("arrange {p}")); json!({"note":format!("the window is at {p}")}) }
            "numbers" => { mac.did("numbers shown".into()); json!(true) }
            "hide_numbers" => { mac.did("numbers hidden".into()); json!(true) }
            "number" => {
                let n = c["number"].as_u64().unwrap() as usize;
                let view = mac.read();
                view["controls"].get(n - 1).cloned().ok_or("There is no such number.")?
            }
            "press" => { let (kind, name) = mac.keys.remove(c["key"].as_str().unwrap_or_default()).ok_or("Control expired")?; mac.press_kind(&kind, &name); json!({"note":""}) }
            "speed" if c["value"].is_null() => json!(100),
            "settings" | "speed" | "close" | "mic" | "silence" => { let what = format!("native {c}"); mac.did(what); json!(true) }
            "sketch" => { mac.did(format!("sketch {text}")); json!(true) }
            "act" => {
                let verb = c["verb"].as_str().unwrap().to_owned();
                if !c["expected"].is_null() && c["expected"][1] != mac.window { return Err("The screen changed. Read again.".into()); }
                let mut note = "";
                match verb.as_str() {
                    "open" => { mac.open(&text); note = "in front"; }
                    "type" => mac.type_(&text),
                    "key" if matches!(text.as_str(), "playpause" | "play" | "pause" | "next" | "previous" | "mute" | "volumeup" | "volumedown" | "brightnessup" | "brightnessdown") => { mac.did(format!("key {text}")); note = "sent"; }
                    "key" => mac.key(&text),
                    "click" | "double" | "right" => match near(&mac, &c["at"]) {
                        Some(r) => mac.press_kind(&r.0, &r.1),
                        None => mac.did(format!("{verb} at nothing")),
                    },
                    "scroll" => { mac.did(format!("scroll {}", c["at"])); mac.top = (mac.top - c["at"][2].as_i64().or(c["at"][2].as_f64().map(|n| n as i64)).unwrap_or(0) * 4).clamp(0, 60); }
                    "quit" => { mac.did(format!("quit {text}")); note = "closed"; }
                    "appearance" => { mac.did(format!("appearance {text}")); note = "sent"; }
                    _ => mac.did(format!("{verb} {} {text}", c["at"]).trim().into()),
                }
                json!({"note":note,"pid":7,"window":mac.window})
            }
            _ => json!(true),
        })
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let shell = std::env::var("FLASH_SHELL").expect("FLASH_SHELL must name tests/cases/shell, so no command reaches this Mac");
    assert!(std::path::Path::new(&shell).is_file());
    let worlds: Value = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let cases = std::fs::read_to_string(&a[2]).unwrap();
    // What was said just before, for requests like "read that again".
    let before: HashMap<String, Vec<String>> = std::fs::read_to_string("tests/cases/before.txt").or_else(|_| std::fs::read_to_string(std::env::var("FLASH_BEFORE").unwrap_or_default())).unwrap_or_default()
        .lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(": ")).map(|(n, w)| (n.into(), w.split(" | ").map(str::to_owned).collect())).collect();
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(&a[3]).unwrap();
    let mut held: Option<(String, Arc<Runtime>, Arc<Desk>, mpsc::Receiver<Value>)> = None;
    let mut fresh = false;
    for line in cases.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let [number, domain, said] = f[..] else { panic!("{line}") };
        if fresh || held.as_ref().is_none_or(|h| h.0 != domain) {
            let (tx, rx) = mpsc::channel();
            let desk = Arc::new(Desk(Mutex::new(Mac::default()), Mutex::new(tx)));
            let home = std::path::PathBuf::from(std::env::var("BENCH_HOME").unwrap()).join(domain.replace(' ', "-"));
            std::fs::create_dir_all(&home).unwrap();
            let app = Runtime::new(desk.clone(), home);
            desk.0.lock().unwrap().worlds = worlds.clone();
            app.configure("haiku".into(), "Be concise and direct.".into(), false).unwrap();
            if domain == "Claude Code projects" || domain == "Compound sessions" { app.choose().unwrap(); }
            app.warm();
            while rx.recv_timeout(Duration::from_secs(90)).expect("the planner never got ready")["kind"] != "brain" {}
            held = Some((domain.into(), app, desk, rx));
        }
        let (_, app, desk, rx) = held.as_ref().unwrap();
        std::thread::sleep(Duration::from_millis(400));
        // One case that pauses or dictates must not silence the next ones.
        app.stop(None);
        while rx.try_recv().is_ok() {}
        desk.0.lock().unwrap().load(&worlds[domain]);
        for words in before.get(number).into_iter().flatten() {
            // Still at work when the case is said, as a person would have it.
            if let Some(words) = words.strip_prefix("& ") {
                desk.0.lock().unwrap().log.clear();
                app.hear(words).unwrap();
                let asked = Instant::now();
                while asked.elapsed() < Duration::from_secs(12) && !desk.0.lock().unwrap().log.iter().any(|l| l.1 == "slice") { std::thread::sleep(Duration::from_millis(30)); }
                while rx.try_recv().is_ok() {}
                continue;
            }
            app.hear(words).unwrap();
            while let Ok(e) = rx.recv_timeout(Duration::from_secs(25)) { if matches!(e["kind"].as_str(), Some("end" | "error" | "drop")) { break; } }
            std::thread::sleep(Duration::from_millis(300));
            while rx.try_recv().is_ok() {}
        }
        desk.0.lock().unwrap().log.clear();
        let began = Instant::now();
        let ms = |at: Instant| at.saturating_duration_since(began).as_secs_f64() * 1000.;
        let heard = app.hear(said);
        let (mut open, mut ends, mut steps, mut spoken) = (std::collections::HashSet::new(), vec![], vec![], vec![]);
        let (mut first, mut done, mut replies, mut asked, mut idle) = (None::<f64>, 0., 0, false, true);
        loop {
            // Control words and settings make no card, so they are over when nothing begins.
            let wait = if open.is_empty() { Duration::from_millis(if idle { 250 } else { 120 }) } else { Duration::from_secs(40).saturating_sub(began.elapsed()) };
            let Ok(e) = rx.recv_timeout(wait) else { break };
            let (id, value) = (e["id"].as_u64().unwrap_or(0), e["value"].as_str().unwrap_or_default().to_owned());
            let now = ms(Instant::now());
            match e["kind"].as_str().unwrap_or_default() {
                // Coding agents run for minutes. That they started is what is checked here.
                "begin" if e["value"]["agent"].is_number() => { first.get_or_insert(now); steps.push(format!("agent started: {}", e["value"]["goal"])); app.stop(Some(id)); }
                "end" | "error" | "drop" if !open.contains(&id) => {}
                "begin" => { idle = false; open.insert(id); }
                "delta" => { first.get_or_insert(now); spoken.push(value); }
                "step" => steps.push(value),
                "status" if value == "Checking" => { first.get_or_insert(now); }
                k @ ("notice" | "voice_setting" | "paused" | "dictating" | "waiting" | "permission") => {
                    first.get_or_insert(now);
                    if open.is_empty() { done = now; }
                    steps.push(format!("{k} {}", e["value"]));
                    if k == "waiting" { app.stop(Some(id)); }
                }
                "timing" if e["value"]["reply_ms"].is_number() => replies += 1,
                "review" => { asked = true; app.hear("no").unwrap(); }
                k @ ("end" | "error" | "drop") => { open.remove(&id); done = now; ends.push(format!("{k} {value}")); }
                _ => {}
            }
        }
        // Out of planner quota: nothing after this says anything about Flash.
        if ends.iter().any(|e: &String| e.contains("hit your") && e.contains("limit")) {
            eprintln!("stopped at case {number}: {ends:?}");
            return;
        }
        let timed_out = !open.is_empty();
        fresh = steps.iter().any(|s: &String| s == "paused true") || before.get(number).is_some_and(|b| b.iter().any(|w| w.contains("Pause")));
        let log = std::mem::take(&mut desk.0.lock().unwrap().log);
        app.stop(None);
        let mac = desk.0.lock().unwrap();
        let log: Vec<_> = log.into_iter().filter(|l| l.1 != "slice").collect();
        let acts: Vec<String> = log.iter().map(|l| l.1.clone()).collect();
        if let Some(act) = log.first().map(|l| ms(l.0)) { first = Some(first.map_or(act, |f| f.min(act))); }
        let fields: Vec<String> = mac.items.iter().filter(|i| i[0] == "field").map(|i| format!("{} = {}", i[1].as_str().unwrap(), i[2].as_str().unwrap_or_default())).collect();
        writeln!(out, "{}", json!({"case":number.parse::<u32>().unwrap(),"domain":domain,"said":said,"first_ms":first,"done_ms":done,"replies":replies,"asked":asked,
            "timeout":timed_out,"failed":heard.err(),"acts":acts,"steps":steps,"say":spoken.concat().trim(),"ends":ends,"app":mac.app,"title":mac.title,"fields":fields})).unwrap();
    }
}

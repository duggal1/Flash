//! Every line of docs/history/use-cases.csv through the real engine and the real planner, on a pretend Mac.
//! Nothing here touches the real screen, apps, files or network, except the planner itself.
//! `FLASH_SHELL=tests/cases/shell cases WORLDS.json CASES.tsv OUT.jsonl`
use flash_engine::{runtime::{Host, Runtime}, Result};
use serde_json::{json, Value};
use std::{collections::HashMap, io::Write, sync::{mpsc, Arc, Mutex}, time::{Duration, Instant}};

#[path = "cases/desktop.rs"]
mod desktop;
#[path = "cases/web.rs"]
mod web;
#[path = "cases/sheet.rs"]
mod sheet;
#[cfg(test)]
#[path = "cases/tests.rs"]
mod interaction_tests;

#[derive(Default)]
struct Mac {
    app: String,
    title: String,
    window: u64,
    previous: Option<desktop::Window>,
    input: String,
    downloads: HashMap<String,String>,
    event: Option<String>,
    folder: Option<Vec<Value>>,
    trash: Vec<String>,
    clipboard: Option<String>,
    drafts: HashMap<String,String>,
    sent_draft: Option<(String, Vec<Value>)>,
    sheet_filter: Option<(usize, String)>,
    items: Vec<Value>,
    focus: Option<String>,
    selection: Option<String>,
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
    ("Field notes on interface feedback", &[
        "Local study fixture · Design lab, 2025 · 20 participants using a voice interface.",
        "Trial A: 300 ms response delay, 2 people repeated the request. Trial B: 1500 ms delay, 12 repeated it.",
        "With an immediate visible status indicator at 1500 ms, 4 participants repeated themselves.",
        "The trial did not measure performance outside the lab.",
    ]),
    ("Interface design · forms and controls", &[
        "North workshop · Interface design notes · 2025 · local sample",
        "An icon alone hid the export option from four of ten participants. With the label Export beside it, all ten found it.",
        "Keep labels visible after typing. Show an error beside the problem field and keep the other answers.",
        "Keyboard review: the focus marker disappeared against the dark header. A contrasting outline made it visible.",
    ]),
    ("Navigation and layout · usability study", &[
        "Field journal · Navigation study · 2024 · local sample",
        "In a checkout exercise, moving Back to a different corner on every screen led to repeated wrong taps.",
        "Keep navigation stable. Reserve a single prominent action for the next step and group secondary controls together.",
        "Test the whole flow at narrow widths, with enlarged text and with keyboard input alone.",
    ]),
    ("Notifications", &["Lee Park mentioned you: great launch notes", "Mira liked your post"]),
];
impl Mac {
    fn load(&mut self, w: &Value) {
        self.downloads.clear();
        self.previous = None;
        self.event = None;
        self.folder = None;
        self.clipboard = None;
        self.drafts.clear();
        self.sent_draft = None;
        self.sheet_filter = None;
        self.trash = w["trash"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect();
        self.input = "External microphone".into();
        self.app = w["app"].as_str().unwrap().into();
        self.title = w["title"].as_str().unwrap().into();
        self.items = w["items"].as_array().unwrap().iter().map(|i| i.clone()).collect();
        self.window += 1;
        self.focus = w["focus"].as_str().map(String::from);
        self.selection = w["selected"].as_str().map(String::from);
        self.keys.clear();
        self.all = false;
        self.top = 0;
        self.log.clear();
    }
    fn did(&mut self, what: String) {
        self.tick += 1;
        self.log.push((Instant::now(), what));
    }
    fn page(&mut self, title: &str, rows: &[&str]) {
        self.focus = None;
        self.selection = None;
        self.all = false;
        self.title = title.into();
        let bars: Vec<Value> = self.items.iter().filter(|i| i[1] == "Address and search bar" || i[1] == "Back").cloned().collect();
        self.items = bars;
        self.items.push(json!(["heading", title]));
        self.items.extend(rows.iter().map(|r| json!(["text", r])));
    }
    fn rows(&self) -> Vec<(String, String, String, i64, i64)> {
        self.items.iter().filter(|item| self.visible_row(item)).enumerate().map(|(n, i)| {
            (i[0].as_str().unwrap().into(), i[1].as_str().unwrap().into(), i[2].as_str().unwrap_or_default().into(), 300 + (n as i64 % 2) * 400, 60 + n as i64 * 26 - self.top)
        }).filter(|r| r.4 > 0).collect()
    }
    fn read(&mut self) -> Value {
        let mut controls = vec![];
        let mut selection = None;
        let items: Vec<String> = self.rows().into_iter().map(|(kind, name, value, x, y)| {
            let role = match kind.as_str() { "button" => "AXButton", "link" => "AXLink", "field" => "AXTextField", "checkbox" => "AXCheckBox", "menu" => "AXPopUpButton", _ => "" };
            if !role.is_empty() {
                self.made += 1;
                let key = format!("k{}", self.made);
                self.keys.insert(key.clone(), (kind.clone(), name.clone()));
                controls.push(json!({"app":self.app,"key":key,"role":role,"label":name,"field":kind == "field","x":x,"y":y}));
            }
            if kind == "field" && self.focus.as_deref() == Some(&name) {
                let length = value.encode_utf16().count();
                let range = if self.all && length != 0 {
                    "all text selected".into()
                } else if let Some((head, tail)) = self.selection.as_deref().and_then(|s| value.rsplit_once(s)) {
                    format!("selected {}..<{} of {length} UTF-16 units", head.encode_utf16().count(), length - tail.encode_utf16().count())
                } else {
                    format!("cursor at {length} of {length} UTF-16 units")
                };
                selection = Some(format!("Focused field at {x} {y}, {range}"));
            }
            if kind == "field" { format!("field \"{name} = \"{}\"\" {x} {y}", ends(&value)) } else { format!("{kind} \"{name}\" {x} {y}") }
        }).collect();
        json!({"pid":7,"window":self.window,"app":self.app,"title":self.title,"selection":selection,"time":self.worlds["_time"].as_str().unwrap_or("09:40"),"pointer":[310,64],"motion":{"major":0,"tick":self.tick},"complete":true,"items":items,"controls":controls})
    }
    fn press_kind(&mut self, kind: &str, name: &str) {
        self.did(format!("press {name}"));
        self.all = false;
        self.selection = None;
        if self.desktop_press(kind, name) || self.web_press(kind,name) { return; }
        if self.app == "Flash" && kind == "button" && self.items.iter().any(|i| i[0] == kind && i[1] == name) {
            match name {
                "Test microphone" => self.items.push(json!(["text", "Input level: 46%"])),
                "Use Zoey" => self.items.push(json!(["text", "Voice: Zoey"])),
                "Resume download" => {
                    self.items.retain(|i| i[1] != name && i[1] != "Harper download interrupted at 57%");
                    self.items.push(json!(["text", "Downloading Harper: 58%"]));
                }
                "Show permission helper" => {
                    self.page("Permissions", &["Accessibility denied", "Microphone allowed", "Screen recording allowed"]);
                    for pane in ["Accessibility","Microphone","Screen Recording"] {
                        self.items.push(json!(["button",format!("Open {pane} settings")]));
                    }
                }
                "Open Microphone settings" => self.open("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"),
                "Open Screen Recording settings" => self.open("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"),
                "Open Accessibility settings" => self.open("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"),
                _ => (),
            }
            return;
        }
        if self.title == "Sound" && kind == "button" {
            if name == "Output" { self.page("Output", &["MacBook Air Speakers"]); return; }
            if name == "Input" {
                self.items = vec![json!(["heading","Sound"]), json!(["text",format!("Input device: {}", self.input)]),
                    json!(["button","MacBook Air Microphone"]),json!(["button","USB Headset"])];
                return;
            }
            if self.items.iter().any(|i| i[0] == "button" && i[1] == name) {
                self.input = name.into();
                self.items[1] = json!(["text",format!("Input device: {name}")]);
                return;
            }
        }
        if self.title.contains("Gmail") && self.items.iter().any(|i| i[1] == name && i[0] == "text") {
            let site = "Gmail";
            self.page(&format!("{name} - {site}"), &[&format!("Whole message. {name}"), "Received today at 09:12"]);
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
                else if name == "Compose" && self.title.contains("Gmail") { self.compose(); }
                else if matches!(name, "Archive" | "Monday, 08:00" | "Tomorrow" | "Later today")
                    && self.title.ends_with(" - Gmail") && self.items.iter().any(|i| i[1] == "Reply") {
                    let gone = self.title.trim_end_matches(" - Gmail").to_owned();
                    let home = self.worlds["Email triage"].clone();
                    self.title = home["title"].as_str().unwrap().into();
                    self.items = home["items"].as_array().unwrap().iter().filter(|i| i[1] != gone.as_str()).cloned().collect();
                    self.items.push(json!(["text", format!("{} {}", if name == "Archive" { "Conversation archived:" } else { "Snoozed until" }, if name == "Archive" { &gone } else { name })]));
                }
                else if name == "Create" {
                    let label = self.items.iter().find(|i| i[1] == "New label name").map(|i| i[2].as_str().unwrap_or_default().to_owned()).unwrap_or_default();
                    self.items.retain(|i| i[1] != "New label name" && i[1] != "Create");
                    if !label.is_empty() {
                        self.items.push(json!(["link", label]));
                        self.items.push(json!(["checkbox",label]));
                    }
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
    fn compose(&mut self) {
        self.page("Compose - Gmail", &[]);
        for field in ["To", "Cc", "Subject", "Message body"] {
            self.items.push(json!(["field",field,""]));
        }
        for button in ["Send", "Attach files", "Discard draft", "More options"] {
            self.items.push(json!(["button",button]));
        }
        self.focus = Some("To".into());
    }
    fn open(&mut self, target: &str) {
        self.did(format!("open {target}"));
        if self.previous.as_ref().is_some_and(|w|w.app.eq_ignore_ascii_case(target)) {
            self.switch_window();
            return;
        }
        let browser = target.starts_with("https://") || target.starts_with("http://");
        if !(browser && self.app == "Google Chrome" || self.app.eq_ignore_ascii_case(target)) {
            self.previous = Some(self.current_window());
        }
        self.sheet_filter = None;
        self.window += 1;
        self.selection = None;
        self.all = false;
        self.focus = None;
        self.top = 0;
        let t = target.to_lowercase();
        if self.open_text(target) || self.web_open(&t) { return; }
        if t == "flash" {
            self.app = "Flash".into();
            let setup = &self.worlds["Startup and access"];
            self.title = setup["title"].as_str().unwrap().into();
            self.items = setup["items"].as_array().unwrap().clone();
            return;
        }
        if t.contains("://") || t.contains('.') || t == "mail" {
            self.app = "Google Chrome".into();
            if t.starts_with("https://mail.google.com/") && t.split(['?', '&', '#'])
                .any(|p| matches!(p, "view=cm" | "compose=new")) {
                self.compose();
                return;
            }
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
                if t.contains("sound") {
                    self.page("Sound", &[]);
                    self.items.push(json!(["button","Input"]));
                    self.items.push(json!(["button","Output"]));
                    return;
                }
                if t.contains("storage") {
                    self.page("Storage", &["Macintosh HD: 42 GB available of 256 GB"]);
                    return;
                }
                if let Some((_, pane, allowed)) = [
                    ("privacy_accessibility", "Accessibility", false),
                    ("privacy_microphone", "Microphone", true),
                    ("privacy_screencapture", "Screen Recording", true)
                ].iter().find(|(id,_,_)| t.contains(id)) {
                    self.page(&format!("Privacy & Security · {pane}"), &[]);
                    self.items.push(json!(["checkbox", if *allowed { "Flash (checked)" } else { "Flash" }]));
                    return;
                }
                let display = t.contains("access");

                self.page(if display { "Accessibility" } else { "Settings" }, &[]);
                if display { self.items.push(json!(["button","Captions"])); }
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
                "google.com" => vec!["Field notes on interface feedback".into(), "Interface design · forms and controls".into(), "Navigation and layout · usability study".into()],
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
        if self.title.contains("Sheets") && self.focus.as_deref()==Some("Grid") {
            self.sheet_type(text);
            return
        }
        let name = self.focus.clone().or_else(|| self.items.iter().find(|i| i[0] == "field" && i[1] != "Address and search bar").map(|i| i[1].as_str().unwrap().to_owned()));
        let Some(name) = name else { return };
        if self.app == "TextEdit" && name == "Text body" {
            if let Some(field) = self.items.iter_mut().find(|f| f[0] == "field" && f[1] == name) {
                let current = field[2].as_str().unwrap_or_default();
                let selected = self.selection.take();
                let (head, tail) = if std::mem::take(&mut self.all) { ("", "") }
                    else { selected.as_deref().and_then(|s| current.rsplit_once(s)).unwrap_or((current, "")) };
                field[2] = json!(format!("{head}{text}{tail}"));
                return;
            }
        }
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
        if self.app == "TextEdit" && self.focus.as_deref()==Some("Find") {self.find_next(); return;}
        if self.desktop_enter() || self.web_enter() { return; }
        let Some(field) = self.focus.clone().filter(|f| f.contains("earch") || f.contains("Find") || f.contains("jump")) else { return };
        let words = self.items.iter().find(|i| i[1] == field.as_str()).map(|i| i[2].as_str().unwrap_or_default().trim().to_owned()).unwrap_or_default();
        if self.title.contains("Gmail") && field == "Search mail" {
            let needle=words.to_lowercase();
            self.items.retain(|i| i[0]!="text" || i[1].as_str().is_some_and(|s|s.to_lowercase().contains(&needle)));
            self.title=format!("{words} - Gmail");
            return;
        }
        self.page(&format!("{words} - results"), &[&format!("Match one: {words}"), &format!("Match two: {words}"), "Two results"]);
        self.items.push(json!(["link", format!("Open {words}")]));
    }
    fn key(&mut self, combo: &str) {
        let lower = combo.to_lowercase().replace(' ', "");
        let k = lower.split('+').map(|key| match key {
            "command" => "cmd", "alt" | "opt" => "option", "backspace" => "delete", _ => key,
        }).collect::<Vec<_>>().join("+");
        self.did(format!("key {k}"));
        if self.desktop_key(&k) || self.web_key(&k) { return; }
        match k.as_str() {
            "tab" => self.tab(),
            "return" | "enter" if self.app == "TextEdit" && self.focus.as_deref() == Some("Text body") => self.type_("\n"),
            "return" | "enter" => self.enter(),
            "cmd+a" => { self.selection = None; self.all = true; }
            "right" | "cmd+right" if self.app == "TextEdit" => { self.selection = None; self.all = false; }
            // Figma's text tool starts a new text layer.
            "t" if self.app == "Figma" => { self.items.push(json!(["field", "New text layer", ""])); self.focus = Some("New text layer".into()); }
            "cmd+delete" | "cmd+backspace" => { self.remove(); }
            "delete" | "backspace" if self.all => self.type_(""),
            "cmd+f" => { self.items.push(json!(["field", "Find in page", ""])); self.focus = Some("Find in page".into()); }
            "cmd+w" if self.app == "Flash" => {
                self.did(format!("closed window {}", self.title));
                self.app = "Finder".into();
                self.window += 1;
                self.items.clear();
                self.page("Desktop", &["Macintosh HD"]);
            }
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
            "arrange" => {
                if c["expected"] != json!([7,mac.window]) { return Err("The window changed.".into()); }
                let p = c["place"].as_str().unwrap_or_default();
                let frame = match p {
                    "left" => [0,25,720,875], "right" => [720,25,720,875],
                    "full" => [0,25,1440,875], "center" => [120,62,1200,800],
                    _ => return Err("Unknown placement.".into()),
                };
                mac.did(format!("arrange {p}"));
                mac.items.retain(|i| i[0] != "frame");
                mac.items.push(json!(["frame",format!("{frame:?}")]));
                json!({"verified":true,"note":format!("the window is at {frame:?}")})
            }
            "numbers" => { mac.did("numbers shown".into()); json!(true) }
            "hide_numbers" => { mac.did("numbers hidden".into()); json!(true) }
            "number" => {
                let n = c["number"].as_u64().unwrap() as usize;
                let view = mac.read();
                view["controls"].get(n - 1).cloned().ok_or("There is no such number.")?
            }
            "press" => { let (kind, name) = mac.keys.remove(c["key"].as_str().unwrap_or_default()).ok_or("Control expired")?; mac.press_kind(&kind, &name); json!({"note":""}) }
            "speed" if c["value"].is_null() => json!(100),
            "settings" => { mac.open("Flash"); mac.did(format!("native {c}")); json!(true) }
            "speed" | "close" | "mic" | "silence" => { let what = format!("native {c}"); mac.did(what); json!(true) }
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

mod support;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    support::isolate(std::path::Path::new(&std::env::var_os("BENCH_HOME").expect("Missing test home")));
    let worlds: Value = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let cases = std::fs::read_to_string(&a[2]).unwrap();
    // What was said just before, for requests like "read that again".
    let before: HashMap<String, Vec<String>> = std::fs::read_to_string("tests/cases/before.txt").or_else(|_| std::fs::read_to_string(std::env::var("FLASH_BEFORE").unwrap_or_default())).unwrap_or_default()
        .lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(": ")).map(|(n, w)| (n.into(), w.split(" | ").map(str::to_owned).collect())).collect();
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(&a[3]).unwrap();
    let mut held: Option<(String, Arc<Runtime>, Arc<Desk>, mpsc::Receiver<Value>)> = None;
    // Space benchmark requests outside the measured interval. The task deadline stays unchanged.
    let spacing = Duration::from_millis(std::env::var("FLASH_CASE_INTERVAL_MS").ok()
        .map(|s| s.parse::<u64>().expect("invalid case interval")).unwrap_or(0));
    let mut next = Instant::now();
    let mut fresh = false;
    for line in cases.lines() {
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        let f: Vec<&str> = line.split('\t').collect();
        let [number, domain, said] = f[..] else { panic!("{line}") };
        if fresh || held.as_ref().is_none_or(|h| h.0 != domain) {
            let (tx, rx) = mpsc::channel();
            let desk = Arc::new(Desk(Mutex::new(Mac::default()), Mutex::new(tx)));
            let home = std::path::PathBuf::from(std::env::var("BENCH_HOME").unwrap()).join(domain.replace(' ', "-"));
            std::fs::create_dir_all(&home).unwrap();
            if !home.join("memory.txt").exists() {
                std::fs::write(home.join("memory.txt"), "Their name is Sam Lee. Their personal email is sam@example.com.\n").unwrap();
            }
            let app = Runtime::new(desk.clone(), home);
            desk.0.lock().unwrap().worlds = worlds.clone();
            app.configure(std::env::var("FLASH_PLANNER").unwrap_or_else(|_| app.planner().into()), "Be concise and direct.".into(), false).unwrap();
            if domain == "Claude Code projects" || domain == "Compound sessions" { app.choose().unwrap(); }
            app.warm();
            support::check_warmup(|wait| rx.recv_timeout(wait));
            held = Some((domain.into(), app, desk, rx));
        }
        let (_, app, desk, rx) = held.as_ref().unwrap();
        std::thread::sleep(Duration::from_millis(400));
        // One case that pauses or dictates must not silence the next ones.
        app.stop(None);
        while rx.try_recv().is_ok() {}
        let screen = worlds["_initial"].get(number).unwrap_or(&worlds[domain]);
        desk.0.lock().unwrap().load(screen);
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
        let mut first_token_ms = None;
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
                "timing" if e["value"]["reply_ms"].is_number() => {
                    replies += 1;
                    if replies == 1 { first_token_ms = e["value"]["first_ms"].as_u64().filter(|ms| *ms > 0); }
                }
                "review" => { asked = true; app.hear("no").unwrap(); }
                k @ ("end" | "error" | "drop") => { open.remove(&id); done = now; ends.push(format!("{k} {value}")); }
                _ => {}
            }
        }
        // Out of planner quota: nothing after this says anything about Flash.
        if ends.iter().any(|e: &String| e.contains("hit your") && e.contains("limit") || e.contains("Codex limit:")) {
            eprintln!("stopped at case {number}: {ends:?}");
            return;
        }
        next = began + spacing * replies.max(1);
        let timed_out = !open.is_empty();
        fresh = steps.iter().any(|s: &String| s == "paused true") || before.get(number).is_some_and(|b| b.iter().any(|w| w.contains("Pause")));
        let log = std::mem::take(&mut desk.0.lock().unwrap().log);
        app.stop(None);
        let mac = desk.0.lock().unwrap();
        let log: Vec<_> = log.into_iter().filter(|l| l.1 != "slice").collect();
        let acts: Vec<String> = log.iter().map(|l| l.1.clone()).collect();
        if let Some(act) = log.first().map(|l| ms(l.0)) { first = Some(first.map_or(act, |f| f.min(act))); }
        let fields: Vec<String> = mac.items.iter().filter(|i| i[0] == "field").map(|i| format!("{} = {}", i[1].as_str().unwrap(), i[2].as_str().unwrap_or_default())).collect();
        writeln!(out, "{}", json!({"case":number.parse::<u32>().unwrap(),"domain":domain,"said":said,"first_ms":first,"first_token_ms":first_token_ms,"done_ms":done,"replies":replies,"asked":asked,
            "timeout":timed_out,"failed":heard.err(),"acts":acts,"steps":steps,"say":spoken.concat().trim(),"ends":ends,"app":mac.app,"title":mac.title,"fields":fields,
            "elapsed_ms":began.elapsed().as_millis() as u64})).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_mail_keeps_the_menu_and_a_new_message_is_blank() {
        let inbox = json!({"app":"Google Chrome","title":"Inbox - Gmail","items":[["text","A"],["text","B"],["button","Compose"]]});
        let mut mac = Mac { worlds: json!({"Email triage":inbox}), ..Mac::default() };
        mac.load(&inbox);
        mac.press_kind("text", "A");
        mac.press_kind("button", "Snooze");
        assert!(mac.items.contains(&json!(["button","Tomorrow"])));
        mac.press_kind("button", "Tomorrow");
        assert!(!mac.items.contains(&json!(["text","A"])));
        assert!(mac.items.contains(&json!(["text","B"])));
        assert!(mac.items.contains(&json!(["text","Snoozed until Tomorrow"])));
        mac.press_kind("button", "Compose");
        assert_eq!(mac.focus.as_deref(), Some("To"));
        let blank = mac.items.clone();
        mac.type_("ada@example.com");
        mac.open("https://mail.google.com/mail/?view=cm&fs=1");
        assert_eq!(mac.items, blank);
        assert!(mac.items.contains(&json!(["field","To",""])));
        assert!(!mac.items.contains(&json!(["text","Message sent"])));
    }

    #[test]
    fn selection_is_observable_and_cleared_between_cases() {
        let mut mac = Mac::default();
        let world = json!({"app":"TextEdit", "title":"Plan.txt", "focus":"Text body",
            "selected":"blue", "items":[["field","Text body","🌿 blue"]]});
        mac.load(&world);
        assert_eq!(mac.read()["selection"], "Focused field at 300 60, selected 3..<7 of 7 UTF-16 units");
        mac.type_("green");
        assert_eq!(mac.items[0][2], "🌿 green");
        mac.key("cmd+a");
        assert_eq!(mac.read()["selection"], "Focused field at 300 60, all text selected");
        mac.type_("line");
        mac.key("return");
        assert_eq!(mac.items[0][2], "line\n");
        mac.key("cmd+a");
        mac.load(&world);
        mac.type_("yellow");
        assert_eq!(mac.items[0][2], "🌿 yellow");
    }

    #[test]
    fn sound_input_changes_only_after_selecting_a_device() {
        let mut mac = Mac::default();
        mac.load(&json!({"app":"Finder","title":"Desktop","items":[]}));
        mac.open("x-apple.systempreferences:com.apple.Sound-Settings.extension");
        mac.press_kind("button","Input");
        assert_eq!(mac.input, "External microphone");
        mac.press_kind("button","USB Headset");
        assert_eq!(mac.input, "USB Headset");
        assert!(mac.read()["items"].as_array().unwrap().iter().any(|v| v.as_str().unwrap().contains("Input device: USB Headset")));
    }
}

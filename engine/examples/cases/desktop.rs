//! State changes for the desktop simulator. Inputs are UI events, never the spoken request.
use super::{json, Mac};

pub(super) struct Window {
    pub(super) app: String,
    title: String,
    items: Vec<serde_json::Value>,
    focus: Option<String>,
    selection: Option<String>,
    filter: Option<(usize, String)>,
    all: bool,
    top: i64,
}

impl Mac {
    pub(super) fn current_window(&self) -> Window {
        Window {
            app: self.app.clone(),
            title: self.title.clone(),
            items: self.items.clone(),
            focus: self.focus.clone(),
            selection: self.selection.clone(),
            filter: self.sheet_filter.clone(),
            all: self.all,
            top: self.top,
        }
    }
    pub(super) fn switch_window(&mut self) {
        let Some(w) = self.previous.take() else {
            return;
        };
        self.previous = Some(self.current_window());
        self.app = w.app;
        self.title = w.title;
        self.items = w.items;
        self.focus = w.focus;
        self.selection = w.selection;
        self.sheet_filter = w.filter;
        self.top = w.top;
        self.all = w.all;
        self.window += 1;
        self.keys.clear();
    }

    pub(super) fn value(&self, field: &str) -> &str {
        self.items
            .iter()
            .find(|i| i[0] == "field" && i[1] == field)
            .and_then(|i| i[2].as_str())
            .unwrap_or_default()
            .trim()
    }

    fn find_panel(&mut self, replace: bool) {
        self.selection = None;
        self.all = true;
        self.focus = Some("Find".into());
        if !self.items.iter().any(|i| i[1] == "Find") {
            self.items.extend([
                json!(["field", "Find", ""]),
                json!(["button", "Find Next"]),
                json!(["button", "Replace"]),
                json!(["button", "Done"]),
            ]);
        }
        if replace && !self.items.iter().any(|i| i[1] == "Replace with") {
            self.items.extend([
                json!(["field", "Replace with", ""]),
                json!(["button", "Replace All"]),
            ]);
        }
    }

    pub(super) fn find_next(&mut self) {
        let query = self.value("Find");
        self.selection = (!query.is_empty() && self.value("Text body").contains(query))
            .then(|| query.to_owned());
        self.all = false;
    }

    fn close_find(&mut self) {
        self.items.retain(|i| {
            !matches!(
                i[1].as_str(),
                Some("Find" | "Find Next" | "Replace" | "Replace with" | "Replace All" | "Done")
            )
        });
        self.focus = Some("Text body".into());
        self.all = false;
    }

    fn clear_editor(&mut self) {
        self.focus = None;
        self.selection = None;
        self.all = false;
    }

    fn edit_event(&mut self, original: Option<&str>) {
        if self.items.iter().any(|i| i[1] == "Starts") {
            return;
        }
        let (start, title) = original.and_then(|s| s.split_once(' ')).unwrap_or(("", ""));
        self.event = original.map(str::to_owned);
        self.items.extend([
            json!(["heading", "Event editor"]),
            json!(["field", "Title", title]),
            json!(["field", "Starts", start]),
            json!(["field", "Ends", ""]),
            json!(["field", "Invitees", ""]),
            json!(["field", "Details", ""]),
            json!(["checkbox", "Private"]),
            json!(["button", "Done"]),
            json!(["button", "Cancel"]),
        ]);
        self.focus = Some("Title".into());
    }

    fn close_event(&mut self, save: bool) {
        let Some(editor) = self.items.iter().position(|i| i[1] == "Event editor") else {
            return;
        };
        let mut event = format!("{} {}", self.value("Starts"), self.value("Title"));
        if save {
            if self.value("Starts").is_empty() || self.value("Title").is_empty() {
                self.items
                    .push(json!(["text", "Enter the title and start time"]));
                return;
            }
            for field in ["Ends", "Invitees", "Details"] {
                let value = self.value(field);
                if !value.is_empty() {
                    event.push_str(&format!(" · {field}: {value}"));
                }
            }
            if self.items.iter().any(|i| i[1] == "Private (checked)") {
                event.push_str(" · Private");
            }
        }
        self.items.truncate(editor);
        if save {
            if let Some(old) = self.event.as_deref() {
                self.items.retain(|i| i[1] != old);
            }
            self.items.push(json!(["text", event]));
        }
        self.event = None;
        self.clear_editor();
    }

    fn selected(&self) -> Option<String> {
        self.items
            .iter()
            .find(|i| i[0] == "row" && i[1].as_str().is_some_and(|s| s.ends_with(" (selected)")))
            .map(|i| {
                i[1].as_str()
                    .unwrap()
                    .trim_end_matches(" (selected)")
                    .to_owned()
            })
    }

    pub(super) fn desktop_press(&mut self, kind: &str, name: &str) -> bool {
        if !self.items.iter().any(|i| i[0] == kind && i[1] == name) {
            return false;
        }
        match (self.app.as_str(), kind, name) {
            ("TextEdit", "button", "Replace") => self.find_panel(true),
            ("TextEdit", "button", "Find Next") => self.find_next(),
            ("TextEdit", "button", "Done") if self.items.iter().any(|i| i[1] == "Find") => {
                self.close_find()
            }
            ("TextEdit", "button", "Replace All") => {
                let needle = self.value("Find");
                if !needle.is_empty() {
                    let body = self
                        .value("Text body")
                        .replace(needle, self.value("Replace with"));
                    if let Some(field) = self.items.iter_mut().find(|i| i[1] == "Text body") {
                        field[2] = json!(body);
                    }
                }
            }
            ("Calendar", "button", "Share screen") => {
                self.items.extend([
                    json!(["button", "This window"]),
                    json!(["button", "Entire screen"]),
                    json!(["button", "Cancel sharing"]),
                ]);
            }
            ("Calendar", "button", "This window" | "Entire screen" | "Cancel sharing") => {
                self.items.retain(|i| {
                    !matches!(
                        i[1].as_str(),
                        Some("This window" | "Entire screen" | "Cancel sharing")
                    )
                });
                if name != "Cancel sharing" {
                    self.items.retain(|i| i[1] != "Share screen");
                    self.items.push(json!(["text", format!("Sharing: {name}")]));
                }
            }
            ("Calendar", "button", "New Event" | "Invite people") => self.edit_event(None),
            ("Calendar", "button", "Done" | "Cancel") => self.close_event(name == "Done"),
            ("Calendar", "text", s) if s.as_bytes().get(2) == Some(&b':') => {
                self.edit_event(Some(s))
            }
            ("Finder", _, "Downloads" | "Desktop") => self.finder_folder(name),
            ("Finder", "button", "Compress") => {
                if let Some(file) = self.selected() {
                    let base = file.split(", ").next().unwrap_or_default();
                    let mut archive = format!("{base}.zip");
                    let mut number = 2;
                    while self.items.iter().any(|i| i[0] == "row" && i[1] == archive) {
                        archive = format!("{base} {number}.zip");
                        number += 1;
                    }
                    self.items.push(json!(["row", archive]));
                }
            }
            ("Finder", "button", "New Folder") => {
                self.items
                    .push(json!(["field", "Folder name", "untitled folder"]));
                self.all = true;
                self.focus = Some("Folder name".into());
            }
            ("Finder", _, "Trash") => {
                self.folder = Some(std::mem::take(&mut self.items));
                self.page("Trash", &[]);
                for file in &self.trash {
                    self.items.push(json!(["row", file]));
                }
                self.items.push(json!(["button", "Put Back"]));
            }
            ("Finder", "button", "Put Back") if self.title == "Trash" => {
                if let Some(file) = self.selected() {
                    self.trash.retain(|s| s != &file);
                    self.items = self.folder.take().unwrap_or_default();
                    self.items.push(json!(["row", file]));
                    self.title = "Documents".into();
                }
            }
            ("System Settings", "button", "Captions") => {
                self.page("Captions", &["Caption size: Medium"]);
                for size in ["Small", "Medium", "Large", "Extra Large"] {
                    self.items.push(json!(["button", size]));
                }
            }
            ("System Settings", "button", size) if self.title == "Captions" => {
                self.items.retain(|i| {
                    !i[1]
                        .as_str()
                        .is_some_and(|s| s.starts_with("Caption size:"))
                });
                self.items
                    .push(json!(["text", format!("Caption size: {size}")]));
            }
            ("Figma", "row", layer) => {
                self.select(layer);
                if let Some(field) = self.items.iter_mut().find(|i| i[1] == "Layer name") {
                    field[2] = json!(layer);
                }
            }
            _ => return false,
        }
        true
    }

    fn finder_folder(&mut self, name: &str) {
        self.folder = Some(std::mem::take(&mut self.items));
        self.page(name, &[]);
        self.items.push(json!(["text", format!("~/{name}")]));
        self.items.push(json!(["field", "Search", ""]));
        self.did(format!("Finder ~/{name}"));
    }

    pub(super) fn desktop_enter(&mut self) -> bool {
        match (self.app.as_str(), self.focus.as_deref()) {
            ("Finder", Some("Folder name")) => {
                let name = self.value("Folder name").trim().to_owned();
                if name.is_empty()
                    || name.contains('/')
                    || self.items.iter().any(|i| i[0] == "row" && i[1] == name)
                {
                    self.items
                        .push(json!(["text", "Choose another folder name"]));
                } else {
                    self.items.retain(|i| i[1] != "Folder name");
                    self.items.push(json!(["row", name]));
                    self.select(&name);
                    self.focus = None;
                }
            }
            ("Finder", Some("Search")) => {
                let query = self.value("Search").to_lowercase();
                let lookup = query
                    .strip_prefix("kind:")
                    .map(|s| format!(".{}", s.trim()))
                    .unwrap_or(query);
                let listing = self.folder.get_or_insert_with(|| self.items.clone());
                self.items = listing
                    .iter()
                    .filter(|i| {
                        i[0] != "row"
                            || i[1]
                                .as_str()
                                .is_some_and(|s| s.to_lowercase().contains(&lookup))
                    })
                    .cloned()
                    .collect();
                self.title = format!("Search results for {lookup}");
            }
            ("Terminal", Some("Terminal input")) => {
                let command = self.value("Terminal input").trim().to_owned();
                if !matches!(command.as_str(), "history" | "fc -l" | "fc -l 1") {
                    return false;
                }
                let history: Vec<_> = self
                    .items
                    .iter()
                    .filter_map(|i| i[1].as_str()?.split_once(" % ").map(|(_, s)| s.to_owned()))
                    .collect();
                self.items
                    .push(json!(["text", format!("~/project % {command}")]));
                for (n, entry) in history.iter().enumerate() {
                    self.items
                        .push(json!(["text", format!("{}  {entry}", n + 1)]));
                }
                if let Some(field) = self.items.iter_mut().find(|i| i[1] == "Terminal input") {
                    field[2] = json!("");
                }
                self.items.push(json!(["text", "~/project %"]));
            }
            _ => return false,
        }
        true
    }

    pub(super) fn open_text(&mut self, target: &str) -> bool {
        let Ok(home) = std::env::var("FLASH_SHELL_HOME") else {
            return false;
        };
        let path = std::path::Path::new(target);
        if path.parent().as_deref() != Some(std::path::Path::new(&home).join("Documents").as_path())
            || !target.ends_with(".txt")
        {
            return false;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        self.app = "TextEdit".into();
        self.items.clear();
        self.page(name, &[]);
        match text_document(name, None) {
            Some(body) => {
                self.items.push(json!(["field", "Text body", body]));
                self.focus = Some("Text body".into());
                self.items.push(json!(["text", "Documents"]));
            }
            None => self
                .items
                .push(json!(["text", "Document unavailable or too large"])),
        }
        true
    }

    pub(super) fn desktop_key(&mut self, key: &str) -> bool {
        match (self.app.as_str(), key) {
            ("TextEdit", "cmd+s")
                if self
                    .items
                    .iter()
                    .any(|i| i[0] == "text" && i[1] == "Documents") =>
            {
                let text = self.value("Text body");
                let saved = text_document(&self.title, Some(text)).as_deref() == Some(text);
                self.items.push(json!([
                    "text",
                    if saved {
                        "Saved to Documents"
                    } else {
                        "Could not save document"
                    }
                ]));
            }
            ("TextEdit", "cmd+f") => self.find_panel(false),
            ("TextEdit", "cmd+option+f" | "option+cmd+f") => self.find_panel(true),
            ("TextEdit", "esc" | "escape") if self.items.iter().any(|i| i[1] == "Find") => {
                self.close_find()
            }
            (_, "cmd+tab") => self.switch_window(),
            ("Terminal", "ctrl+c")
                if self.items.iter().any(|i| {
                    i[1].as_str()
                        .is_some_and(|s| s.starts_with("Foreground process: "))
                }) =>
            {
                self.items.retain(|i| {
                    !i[1]
                        .as_str()
                        .is_some_and(|s| s.starts_with("Foreground process: "))
                });
                self.items.push(json!(["text", "^C"]));
                self.items.push(json!(["text", "~/project %"]));
                self.focus = Some("Terminal input".into());
            }
            ("Terminal", "cmd+k") => {
                self.items.retain(|i| i[0] == "field");
                self.items.push(json!(["text", "~/project %"]));
                self.focus = Some("Terminal input".into());
            }
            ("Finder", "cmd+option+l" | "option+cmd+l") => self.finder_folder("Downloads"),
            ("Finder", "cmd+f") if self.items.iter().any(|i| i[1] == "Search") => {
                self.focus = Some("Search".into());
                self.all = true;
            }
            ("Finder", "cmd+delete") if self.title == "Documents" => {
                if let Some(file) = self.selected() {
                    self.remove();
                    self.trash.push(file);
                }
            }
            ("Finder", "cmd+option+c") => {
                if let Some(file) = self.selected() {
                    self.clipboard = Some(format!(
                        "~/Documents/{}",
                        file.split(", ").next().unwrap_or_default()
                    ));
                }
            }
            ("Finder", "cmd+z") if !self.trash.is_empty() && self.title == "Documents" => {
                if let Some(file) = self.trash.pop() {
                    self.items.push(json!(["row", file]));
                }
            }
            _ => return false,
        }
        true
    }
}

/// File operations use the same disposable sandbox as the planner. Neither the
/// name nor the document contents are interpreted as shell commands.
fn text_document(name: &str, body: Option<&str>) -> Option<String> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    if body.is_some_and(|s| s.len() > 65536) {
        return None;
    }
    let mut child = Command::new(std::env::var_os("FLASH_SHELL")?)
        .env_clear()
        .env("HOME", std::env::var_os("FLASH_SHELL_HOME")?)
        .env("PATH", "/usr/bin:/bin")
        .args([
            if body.is_some() {
                "--save-text"
            } else {
                "--read-text"
            },
            name,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    if let Some(text) = body {
        child.stdin.take()?.write_all(text.as_bytes()).ok()?;
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() || out.stdout.len() > 65536 {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

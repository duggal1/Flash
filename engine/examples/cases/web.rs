//! Interactive controls on the local desktop's sites.
use super::{json, Mac};

impl Mac {
    fn conversation(&mut self, contact: &str) {
        if let Some(field) = self.items.iter().find(|i| {
            i[0] == "field" && i[1].as_str().is_some_and(|s| s.starts_with("Message to "))
        }) {
            let label = field[1].as_str().unwrap().to_owned();
            self.drafts
                .insert(label.clone(), self.value(&label).to_owned());
        }
        self.items
            .retain(|i| !i[1].as_str().is_some_and(|s| s.starts_with("Message to ")));
        let name = format!("Message to {contact}");
        self.items.push(json!([
            "field",
            name,
            self.drafts.get(&name).cloned().unwrap_or_default()
        ]));
        self.focus = Some(name);
        self.title = format!("{contact} - Messages / X");
    }

    pub(super) fn web_open(&mut self, address: &str) -> bool {
        let url = address
            .trim_start_matches("https://")
            .trim_start_matches("www.");
        if let Some(q) = url.strip_prefix("youtube.com/results?search_query=") {
            self.app = "Google Chrome".into();
            self.video_results(q);
        } else if url.trim_end_matches('/') == "docs.new"
            || (url.starts_with("docs.google.com/document/")
                && url
                    .split(['?', '#'])
                    .next()
                    .is_some_and(|s| s.ends_with("/create")))
        {
            self.app = "Google Chrome".into();
            self.page("Untitled document - Google Docs", &[]);
            self.items.retain(|i| i[1] != "Address and search bar");
            self.items.push(json!([
                "field",
                "Address and search bar",
                "https://docs.google.com/document/d/local/edit"
            ]));
            self.items.push(json!(["field", "Document body", ""]));
            self.items.push(json!(["field", "Comment", ""]));
            for b in ["File", "Insert", "Format", "Comment", "Share"] {
                self.items.push(json!(["button", b]));
            }
            self.focus = Some("Document body".into());
        } else if url == "music.youtube.com" || url.starts_with("music.youtube.com/") {
            self.app = "Google Chrome".into();
            self.page("YouTube Music", &["Recently played", "Queue · 6 tracks"]);
            self.items.extend([
                json!(["field", "Search", ""]),
                json!(["button", "Play"]),
                json!(["button", "Next"]),
            ]);
        } else if url.starts_with("github.com/duggal1/flash") {
            self.app = "Google Chrome".into();
            if url.contains("/pull/") || url.ends_with("/files") {
                self.repository_changes();
            } else if url.trim_end_matches('/') == "github.com/duggal1/flash" {
                self.repository();
            } else {
                return false;
            }
        } else {
            return false;
        }
        true
    }

    fn video_results(&mut self, query: &str) {
        let words = query.replace(['+', '-'], " ").replace("%20", " ");
        self.page(&format!("{words} - YouTube"), &[]);
        self.items.retain(|i| i[1] != "Address and search bar");
        self.items.extend([
            json!(["field", "Search", words]),
            json!([
                "field",
                "Address and search bar",
                format!("https://www.youtube.com/results?search_query={query}")
            ]),
        ]);
        for suffix in [
            "official channel",
            "explained, 12 min",
            "live session, 48 min",
        ] {
            self.items
                .push(json!(["link", format!("{words} {suffix}")]));
        }
    }

    fn repository(&mut self) {
        let w = &self.worlds["GitHub and development"];
        self.title = w["title"].as_str().unwrap_or_default().to_owned();
        self.items = w["items"].as_array().cloned().unwrap_or_default();
        self.focus = None;
    }

    fn repository_changes(&mut self) {
        self.page(
            "#42 Streaming voice input - GitHub",
            &[
                "Opened by mira · Open · Review required",
                "Build on windows failed, missing dependency cmake",
                "brain.rs: - pub fn ask(text: &str, picture: Option<&str>)",
                "brain.rs: + pub fn ask(text: &str, pictures: &[&str])",
                "agent.rs: - brain.ask(text, picture)",
                "agent.rs: + brain.ask(text, &frames)",
                "README.md: removed the single-picture call. No compatibility wrapper.",
            ],
        );
        for b in [
            "Reviewers",
            "Assignees",
            "Labels",
            "Review changes",
            "Comment",
        ] {
            self.items.push(json!(["button", b]));
        }
        self.items.push(json!(["field", "Add a comment", ""]));
    }

    pub(super) fn web_enter(&mut self) -> bool {
        if self.title.contains("YouTube") && self.focus.as_deref() == Some("Search") {
            let query = self.value("Search").replace(' ', "+");
            if !query.is_empty() {
                self.video_results(&query);
            }
            return true;
        }
        if self.title.contains("Sheets") && self.sheet_enter() {
            return true;
        }
        false
    }

    pub(super) fn web_key(&mut self, key: &str) -> bool {
        if self.title.contains("Docs") {
            match key {
                "cmd+shift+8" if self.focus.as_deref() == Some("Document body") => {
                    self.toggle_bullets()
                }
                "cmd+option+m" => self.focus = Some("Comment".into()),
                "cmd+return" if self.focus.as_deref() == Some("Comment") => self.comment(),
                _ => return false,
            }
            return true;
        }
        false
    }

    fn toggle_bullets(&mut self) {
        let all = self.all;
        if let Some(field) = self.items.iter_mut().find(|i| i[1] == "Document body") {
            let body = field[2].as_str().unwrap_or_default();
            let lines: Vec<_> = body
                .split('\n')
                .enumerate()
                .map(|(n, s)| {
                    if n > 0 && !all {
                        return s.to_owned();
                    }
                    if let Some(rest) = s.strip_prefix("• ") {
                        rest.to_owned()
                    } else {
                        format!("• {s}")
                    }
                })
                .collect();
            field[2] = json!(lines.join("\n"));
        }
    }

    fn comment(&mut self) {
        let words = self.value("Comment").to_owned();
        if words.is_empty() {
            self.focus = Some("Comment".into());
            return;
        }
        self.items
            .push(json!(["text", format!("Comment by you: {words}")]));
        if let Some(field) = self
            .items
            .iter_mut()
            .find(|i| i[0] == "field" && i[1] == "Comment")
        {
            field[2] = json!("");
        }
        self.focus = None;
    }

    fn move_selected_mail(&mut self, action: &str) {
        let selected: Vec<_> = self
            .items
            .iter()
            .filter(|i| i[0] == "checkbox")
            .filter_map(|i| {
                let label = i[1]
                    .as_str()?
                    .strip_prefix("Select ")?
                    .strip_suffix(" (checked)")?;
                Some(label.split(" · ").next()?.to_string())
            })
            .collect();
        let mut moved = 0;
        self.items.retain(|i| {
            let label = i[1].as_str().unwrap_or_default();
            if i[0] == "checkbox" && label.starts_with("Select ") && label.ends_with(" (checked)") {
                return false;
            }
            if i[0] == "text"
                && label
                    .split_once(':')
                    .is_some_and(|(from, _)| selected.iter().any(|s| s == from))
            {
                moved += 1;
                return false;
            }
            !matches!(label, "Later today" | "Tomorrow" | "Monday, 08:00")
        });
        let result = if moved == 0 {
            "No conversations selected".into()
        } else if action == "Archive" {
            format!("{moved} conversations archived")
        } else {
            format!("{moved} conversations snoozed until {action}")
        };
        self.items.push(json!(["text", result]));
    }

    pub(super) fn web_press(&mut self, kind: &str, name: &str) -> bool {
        if self.app != "Google Chrome" || !self.items.iter().any(|i| i[0] == kind && i[1] == name) {
            return false;
        }
        if self.title.contains("Sheets") && kind == "button" {
            return self.sheet_press(name);
        }
        match (kind, name) {
            ("button", "Bulleted list") if self.title.contains("Docs") => self.toggle_bullets(),
            ("button", "2 by 2" | "3 by 3" | "4 by 4") if self.title.contains("Docs") => {
                let size = name.as_bytes()[0] - b'0';
                self.items.push(json!(["heading", format!("Table {name}")]));
                for row in 1..=size {
                    for column in 1..=size {
                        self.items
                            .push(json!(["field", format!("Cell {row},{column}"), ""]));
                    }
                }
                self.focus = Some("Cell 1,1".into());
            }
            ("button", "Comment" | "Comment on selection") if self.title.contains("Docs") => {
                self.comment()
            }
            ("text", s) if self.title.contains("Messages") && s.contains(": ") => {
                let (contact, _) = s.split_once(": ").unwrap();
                self.conversation(contact);
            }
            ("link", "Code" | "duggal1/flash") if self.title.contains("GitHub") => {
                self.repository()
            }
            ("link" | "button", "Files changed" | "#42 Streaming voice input")
                if self.title.contains("GitHub") =>
            {
                self.repository_changes()
            }
            ("link", s) if self.title.contains("YouTube") && s.ends_with("official channel") => {
                self.page(&format!("{s} - YouTube"), &["Latest uploads"]);
                self.items.extend([
                    json!(["button", "Videos"]),
                    json!(["button", "Latest"]),
                    json!(["link", "How voice works, 12 min · 2 days ago"]),
                    json!(["link", "Streaming explained, 8 min · 5 days ago"]),
                ]);
            }
            ("button", "Subtitles") if self.title.contains("YouTube") => {
                for b in ["English", "Español", "Off"] {
                    self.items.push(json!(["button", b]));
                }
            }
            ("button", "English" | "Español" | "Off") if self.title.contains("YouTube") => {
                self.swap("Subtitles/closed captions", &format!("Captions: {name}"));
                self.swap("Subtitles/closed captions on", &format!("Captions: {name}"));
                self.items
                    .retain(|i| !matches!(i[1].as_str(), Some("English" | "Español" | "Off")));
            }
            ("button", "Show transcript") if self.title.contains("YouTube") => {
                self.swap(name, "Hide transcript");
                self.items.extend([
                    json!(["heading", "Transcript"]),
                    json!(["text", "0:00 Today we look at voice interaction."]),
                    json!([
                        "text",
                        "1:24 Short waits feel instant. Long waits break trust."
                    ]),
                ]);
            }
            ("button", "Archive" | "Later today" | "Tomorrow" | "Monday, 08:00")
                if self.title.contains("Gmail")
                    && self.items.iter().any(|i| i[1] == "Search mail") =>
            {
                self.move_selected_mail(name)
            }
            ("button", "Send") if self.title.contains("Gmail") => {
                if self.value("To").trim().is_empty() {
                    self.items.push(json!(["text", "A recipient is required"]));
                    return true;
                }
                self.sent_draft = Some((self.title.clone(), self.items.clone()));
                self.page("Sent - Gmail", &["Message sent"]);
                self.items.push(json!(["button", "Undo"]));
            }
            ("button", "Undo") if self.title == "Sent - Gmail" => {
                let Some((title, items)) = self.sent_draft.take() else {
                    return false;
                };
                self.title = title;
                self.items = items;
                self.items
                    .push(json!(["text", "Sending undone. Draft restored."]));
            }
            ("button", "Apply") if self.title.contains("Gmail") => {
                let labels: Vec<_> = self
                    .items
                    .iter()
                    .filter(|i| i[0] == "checkbox")
                    .filter_map(|i| i[1].as_str()?.strip_suffix(" (checked)"))
                    .filter(|s| !s.starts_with("Select "))
                    .collect();
                if labels.is_empty() {
                    return true;
                }
                let labels = labels.join(", ");
                let mut count = 0;
                for i in &mut self.items {
                    if i[0] != "checkbox" {
                        continue;
                    }
                    if let Some(label) = i[1].as_str().and_then(|s| s.strip_suffix(" (checked)")) {
                        if label.starts_with("Select ") {
                            i[1] = json!(format!("{label} · {labels}"));
                            count += 1;
                        } else {
                            i[1] = json!(label);
                        }
                    }
                }
                self.items.push(json!([
                    "text",
                    format!("{labels} applied to {count} conversations")
                ]));
            }
            _ => return false,
        }
        true
    }
}

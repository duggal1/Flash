//! Closed grammar for local accessibility controls. Free-form goals stay with the planner.
use crate::{Mode, Request, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    pub mode: Mode,
    pub goal: String,
    #[serde(default = "one")]
    pub agents: u8,
    #[serde(default)]
    pub app: String,
}
fn one() -> u8 {
    1
}

pub fn expand(parent: &Request, tasks: &[Goal]) -> Result<Vec<(Request, String)>> {
    if parent.mode != Mode::Route
        || tasks.is_empty()
        || tasks.len() > 10
        || tasks.iter().map(|t| usize::from(t.agents)).sum::<usize>() > 15
    {
        return Err("Choose one to ten independent tasks within fifteen worker slots.".into());
    }
    tasks
        .iter()
        .map(|task| {
            if task.mode == Mode::Route
                || task.app.len() > 100
                || task.app.chars().any(char::is_control)
            {
                return Err("Invalid task or destination.".into());
            }
            let r = Request {
                goal: task.goal.clone(),
                mode: task.mode,
                agents: task.agents,
                context: vec![],
                ..parent.clone()
            };
            r.validate()?;
            Ok((r, task.app.trim().to_string()))
        })
        .collect()
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Stop(Option<u64>),
    Hush,
    Mute,
    Pause,
    Wake,
    Settings(bool),
    Access,
    Project,
    Status,
    Repeat(Option<u64>),
    Help,
    Review(bool, u64),
    Dictate(bool),
    Text(String),
    Local(String, String),
    Task(Mode, String, u8),
    Free(String),
    Ignore,
}
pub fn number(s: &str) -> Option<u64> {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        return s.parse().ok();
    }
    let mut v = 0u64;
    let mut tens = false;
    for w in s.split_whitespace() {
        let n = match w {
            "zero" | "oh" => 0,
            "one" => 1,
            "two" => 2,
            "three" => 3,
            "four" => 4,
            "five" => 5,
            "six" => 6,
            "seven" => 7,
            "eight" => 8,
            "nine" => 9,
            "ten" => 10,
            "eleven" => 11,
            "twelve" => 12,
            "thirteen" => 13,
            "fourteen" => 14,
            "fifteen" => 15,
            "sixteen" => 16,
            "seventeen" => 17,
            "eighteen" => 18,
            "nineteen" => 19,
            "twenty" => 20,
            "thirty" => 30,
            "forty" => 40,
            "fifty" => 50,
            "sixty" => 60,
            "seventy" => 70,
            "eighty" => 80,
            "ninety" => 90,
            _ => return None,
        };
        v = if tens && n < 10 {
            v + n
        } else {
            v.checked_mul(10)?.checked_add(n)?
        };
        tens = n >= 20;
    }
    (!s.trim().is_empty()).then_some(v)
}
fn trimmed(s: &str) -> &str {
    s.trim().trim_end_matches(['.', ',', '!', '?']).trim_end()
}
const WEB: &[(&str, &str)] = &[
    ("youtube", "youtube"),
    ("you tube", "youtube"),
    ("chatgpt", "chatgpt"),
    ("chat gpt", "chatgpt"),
    ("chat g p t", "chatgpt"),
    ("google docs", "google docs"),
    ("google drive", "google drive"),
    ("wikipedia", "wikipedia"),
    ("github", "github"),
    ("git hub", "github"),
    ("gmail", "gmail"),
    ("g mail", "gmail"),
    ("x", "x"),
    ("twitter", "x"),
    ("google", "google"),
    ("x messages", "x messages"),
    ("twitter messages", "x messages"),
];
fn known_site(query: &str) -> Option<&'static str> {
    WEB.iter()
        .find_map(|&(spoken, site)| (spoken == query).then_some(site))
}
const APPS: &[&str] = &[
    "Google Chrome",
    "Calendar",
    "Maps",
    "Music",
    "Reminders",
    "Calculator",
    "Messages",
    "Photos",
    "Preview",
    "Terminal",
    "Safari",
    "Finder",
    "Notes",
    "Mail",
    "Visual Studio Code",
];

fn known_app(query: &str) -> Option<&'static str> {
    match query {
        "chrome" => Some("Google Chrome"),
        "code" => Some("Visual Studio Code"),
        _ => APPS
            .iter()
            .copied()
            .find(|name| query.eq_ignore_ascii_case(name)),
    }
}

pub fn parse(original: &str, dictating: bool, paused: bool) -> Command {
    use Command::*;
    let raw = original.trim();
    let mut text = trimmed(raw);
    for pre in ["hey flash, ", "hey flash ", "flash, ", "flash "] {
        if text
            .get(..pre.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(pre))
        {
            text = text[pre.len()..].trim_start();
            break;
        }
    }
    let lower = text.to_ascii_lowercase();
    let s = lower.as_str();
    if s.is_empty() {
        return Ignore;
    }
    match s {
        "stop" | "stop everything" | "cancel everything" | "stop all" | "stop all tasks" => {
            return Stop(None)
        }
        "mute microphone" | "mute the microphone" | "turn off microphone" => return Mute,
        "resume listening" | "wake up" | "resume commands" => return Wake,
        "pause listening" | "pause commands" | "go to sleep" => return Pause,
        "stop dictation" | "end dictation" | "finish dictation" => return Dictate(false),
        _ => (),
    }
    if paused {
        return Ignore;
    }
    if dictating {
        return Text(match s {
            "new line" => "\n".into(),
            "new paragraph" => "\n\n".into(),
            _ => raw.to_owned(),
        });
    }
    // Normalize only a complete launch request. Never strip words from dictated or typed content.
    let mut request = s;
    for prefix in ["can you ", "could you ", "would you ", "will you "] {
        if let Some(rest) = request.strip_prefix(prefix) {
            request = rest;
            break;
        }
    }
    request = request.strip_prefix("please ").unwrap_or(request);
    let launch = ["open up ", "open ", "launch "]
        .iter()
        .find_map(|prefix| request.strip_prefix(prefix));
    let normalized;
    let (text, s) = if let Some(query) = launch {
        let start = s.len() - query.len();
        let end = [" for me please", " for me", ", please", " please"]
            .iter()
            .find_map(|suffix| query.strip_suffix(suffix))
            .unwrap_or(query)
            .len();
        let app = &text[start..start + end];
        normalized = (
            format!("open {app}"),
            format!("open {}", app.to_ascii_lowercase()),
        );
        (normalized.0.as_str(), normalized.1.as_str())
    } else {
        (text, s)
    };
    match s {
        "open new tab" | "open a new tab" | "open another tab" => {
            return Local("key".into(), "new tab".into())
        }
        "use the other voice" | "switch voices" | "switch voice" => {
            return Local("preference".into(), "toggle_voice".into())
        }
        "turn spoken replies off" | "disable spoken replies" => {
            return Local("preference".into(), "quiet".into())
        }
        "turn spoken replies on" | "enable spoken replies" => {
            return Local("preference".into(), "speak".into())
        }
        "increase noise rejection" | "decrease microphone sensitivity" => {
            return Local("preference".into(), "less_sensitive".into())
        }
        "lower the microphone threshold" | "increase microphone sensitivity" => {
            return Local("preference".into(), "more_sensitive".into())
        }
        "approve" | "reject" => return Local("review".into(), s.into()),
        "start dictation" | "dictate" => return Dictate(true),
        "stop speaking"
        | "interrupt the current response"
        | "stop talking"
        | "be quiet"
        | "silence" => return Hush,
        "settings" | "open settings" | "open preferences" => return Settings(true),
        "close settings" | "hide settings" => return Settings(false),
        "show numbered controls" | "show numbers" | "list controls" | "show controls" => {
            return Local("numbers".into(), String::new())
        }
        "hide numbers" | "hide controls" => return Local("clear_numbers".into(), String::new()),
        "show proposals" | "open proposals" => return Local("proposals".into(), String::new()),
        "show flash in finder" => return Local("reveal".into(), String::new()),
        "show microphone permissions" => return Local("microphone".into(), String::new()),
        "open accessibility settings" | "open accessibility" | "set up accessibility" => {
            return Access
        }
        "choose project" | "choose folder" => return Project,
        "list running tasks"
        | "report unfinished goals"
        | "status"
        | "what are you doing"
        | "read my tasks"
        | "list tasks" => return Status,
        "read that again"
        | "read the last result"
        | "repeat"
        | "say that again"
        | "repeat that" => return Repeat(None),
        "tell me what i can say" | "help" | "what can i say" => return Help,
        _ => (),
    }
    for prefix in [
        "stop task ",
        "cancel task ",
        "read task ",
        "repeat task ",
        "approve ",
        "reject ",
        "deny ",
    ] {
        if let Some(n) = s.strip_prefix(prefix) {
            let Some(id) = number(&n.replace('-', " ")) else {
                return Ignore;
            };
            return match prefix {
                "stop task " | "cancel task " => Stop(Some(id)),
                "read task " | "repeat task " => Repeat(Some(id)),
                _ => Review(prefix == "approve ", id),
            };
        }
    }
    for (prefix, action) in [
        ("press number ", "press"),
        ("click number ", "press"),
        ("point to number ", "point"),
        ("focus number ", "focus"),
    ] {
        if let Some(n) = s.strip_prefix(prefix) {
            return number(&n.replace('-', " "))
                .map(|n| Local(action.into(), n.to_string()))
                .unwrap_or(Ignore);
        }
    }
    if s.starts_with("terminal draft ") {
        return Local("terminal".into(), text[15..].to_string());
    }
    if s.starts_with("type ") || s.starts_with("dictate ") {
        return Text(text.split_once(' ').unwrap().1.into());
    }
    if let Some(rest) = s
        .strip_prefix("tell ")
        .and_then(|r| r.strip_prefix("task "))
    {
        if let Some((n, _)) = rest.split_once(' ') {
            if let Some(id) = number(n) {
                return Local("follow".into(), format!("{} {}", id, &text[11 + n.len()..]));
            }
        }
    }
    if s.contains(" new task ") {
        return Free(trimmed(original).into());
    }
    if [
        " and ",
        " then ",
        " also ",
        " while ",
        " at the same time ",
        ", ",
    ]
    .iter()
    .any(|&t| s.contains(t))
    {
        return Free(trimmed(original).into());
    }
    for (prefix, kind) in [
        ("point to ", "point_label"),
        ("click ", "activate_label"),
        ("focus ", "focus_label"),
    ] {
        if let Some(raw) = s.strip_prefix(prefix) {
            let name = raw.strip_prefix("the ").unwrap_or(raw);
            if name.is_empty()
                || name.chars().count() > 88
                || name.chars().any(char::is_control)
                || [
                    "first ",
                    "second ",
                    "last ",
                    "next ",
                    "previous ",
                    "other ",
                    "all ",
                    "every ",
                ]
                .iter()
                .any(|p| name.starts_with(p))
                || [" if ", " or ", " unless ", " before ", " after ", " when "]
                    .iter()
                    .any(|p| name.contains(p))
            {
                return Free(text.into());
            }
            if s == "focus address bar" {
                return Local("key".into(), "address".into());
            }
            return Local(kind.into(), text[text.len() - name.len()..].into());
        }
    }
    if let Some(query) = s
        .strip_prefix("open ")
        .or_else(|| s.strip_prefix("visit "))
        .or_else(|| s.strip_prefix("launch "))
    {
        if let Some(site) = known_site(query) {
            return Local("web".into(), site.into());
        }
        if s.starts_with("visit ") {
            return Free(text.into());
        }
        if ["my ", "the ", "a ", "an ", "last ", "another ", "current "]
            .iter()
            .any(|p| query.starts_with(p))
            || [
                " at login",
                " if ",
                " when ",
                " in ",
                " with ",
                " from ",
                " on ",
                " after ",
                " before ",
            ]
            .iter()
            .any(|p| query.contains(p))
        {
            return Free(text.into());
        }
        if !query.is_empty()
            && query.len() < 64
            && query
                .chars()
                .all(|c| c.is_alphanumeric() || " -".contains(c))
        {
            let app = known_app(query).unwrap_or_else(|| text.split_once(' ').unwrap().1);
            return Local("launch".into(), app.into());
        }
    }
    for site in ["youtube", "gmail", "github", "google", "chrome"] {
        for prefix in [format!("search {site} for "), format!("find on {site} ")] {
            if s.starts_with(&prefix) {
                return Local(site.into(), text[prefix.len()..].into());
            }
        }
    }
    let shortcut = match s {
        "scroll down" | "page down" => "page down",
        "scroll up" | "page up" => "page up",
        "go back" | "back" => "back",
        "go forward" => "forward",
        "new tab" => "new tab",
        "next tab" => "next tab",
        "previous tab" => "previous tab",
        "find on page" => "find",
        "address bar" => "address",
        "zoom in" => "zoom in",
        "zoom out" => "zoom out",
        "go to the next field" | "next field" => "tab",
        "choose the previous field" | "previous field" => "backtab",
        "select all" => "select all",
        "copy selection" => "copy",
        "scroll to the top" | "move to start" => "home",
        "scroll to the bottom" | "move to end" => "end",
        "read the selection aloud" | "read selection" | "read selected text" => "read",
        "move left" | "go left" => "left",
        "move right" | "go right" => "right",
        "move up" => "up",
        "move down" => "down",
        "jump" => "space",
        "undo" | "undo the last edit" | "undo that" => "undo",
        "redo" | "redo that" => "redo",
        _ => s.strip_prefix("press ").unwrap_or(""),
    };
    if [
        "left",
        "right",
        "up",
        "down",
        "tab",
        "space",
        "escape",
        "enter",
        "delete",
        "backtab",
        "next tab",
        "previous tab",
        "new tab",
        "page up",
        "page down",
        "back",
        "forward",
        "find",
        "address",
        "zoom in",
        "zoom out",
        "select all",
        "copy",
        "home",
        "end",
        "read",
        "undo",
        "redo",
    ]
    .contains(&shortcut)
    {
        return Local("key".into(), shortcut.into());
    }
    for (prefix, mode) in [
        ("ask ", Mode::Chat),
        ("guide me ", Mode::Guide),
        ("control ", Mode::Control),
        ("review project ", Mode::Code),
    ] {
        if s.starts_with(prefix) {
            return Task(mode, text[prefix.len()..].into(), 1);
        }
    }
    if let Some(rest) = s.strip_prefix("spawn ") {
        if let Some((n, _)) = rest.split_once(" claude code agents ") {
            if let Some(count @ 1..=8) = number(n) {
                return Task(Mode::Code, text.into(), count as u8);
            }
        }
    }
    Free(text.into())
}
/// The explicit separator is never applied to dictated text.
pub fn split(s: &str) -> Vec<&str> {
    let lower = s.to_ascii_lowercase();
    let mut start = 0;
    let mut out = Vec::new();
    for (i, k) in lower.match_indices(" new task ") {
        out.push(trimmed(&s[start..i]));
        start = i + k.len()
    }
    out.push(trimmed(&s[start..]));
    out
}

/// Only complete independent launches qualify. A query, a negation, a
/// dependent instruction or a literal keeps the whole sentence with its owner.
#[cfg(feature = "native")]
pub(crate) fn launches(text: &str) -> Option<Vec<(String, String)>> {
    let raw = trimmed(text).to_ascii_lowercase();
    let mut request = raw.as_str();
    for prefixes in [
        &["hey flash, ", "hey flash ", "flash, ", "flash "][..],
        &["could you ", "would you ", "will you ", "can you "],
        &["please "],
    ] {
        request = prefixes
            .iter()
            .find_map(|p| request.strip_prefix(p))
            .unwrap_or(request);
    }
    let request = [" for me please", " for me", ", please", " please"]
        .iter()
        .find_map(|p| request.strip_suffix(p))
        .unwrap_or(request);
    // ASR may remove internal commas. Require an explicit list marker,
    // then consume whole known names only. Never infer a list from an app name.
    let list = request.replace(", and ", ",").replace(" and ", ",");
    if !list.contains(',') {
        return None;
    }
    let mut out = Vec::new();
    for item in list.split(',') {
        let piece = item.trim();
        let verb = [
            "open up ",
            "open ",
            "launch ",
            "please open ",
            "please launch ",
        ]
        .iter()
        .find_map(|prefix| piece.strip_prefix(prefix));
        if verb.is_none() && out.is_empty() {
            return None;
        }
        let mut rest = verb.unwrap_or(piece);
        if rest.is_empty() {
            return None;
        }
        while !rest.is_empty() {
            // Match "Google Chrome" as one name, never "Google" plus "Chrome".
            let name = WEB
                .iter()
                .map(|&(spoken, _)| spoken)
                .chain(APPS.iter().copied())
                .chain(["chrome", "code"])
                .filter(|name| {
                    rest.get(..name.len())
                        .is_some_and(|head| head.eq_ignore_ascii_case(name))
                        && (rest.len() == name.len() || rest.as_bytes()[name.len()] == b' ')
                })
                .max_by_key(|name| name.len())?;
            let destination = if let Some(app) = known_app(name) {
                ("launch".to_owned(), app.to_owned())
            } else {
                let site = known_site(name)?;
                ("web".to_owned(), site.to_owned())
            };
            if out.len() >= 10 || out.contains(&destination) {
                return None;
            }
            out.push(destination);
            rest = rest[name.len()..].trim_start();
        }
    }
    (2..=10).contains(&out.len()).then_some(out)
}
#[cfg(all(feature = "native", test))]
mod lists {
    use super::*;
    #[test]
    fn brand_spacing_is_bounded_to_destinations_and_respects_deduplication() {
        for (spoken, canonical) in [
            ("chat gpt", "chatgpt"),
            ("chat g p t", "chatgpt"),
            ("you tube", "youtube"),
            ("git hub", "github"),
            ("g mail", "gmail"),
        ] {
            assert_eq!(
                parse(&format!("open {spoken}"), false, false),
                Command::Local("web".into(), canonical.into())
            );
            assert_eq!(
                launches(&format!("open notes {spoken} and music")),
                launches(&format!("open notes, {canonical} and music"))
            );
            assert!(launches(&format!("open {canonical} and {spoken}")).is_none());
            assert_eq!(
                parse(&format!("type {spoken}"), false, false),
                Command::Text(spoken.to_string())
            );
        }
    }
    #[test]
    fn spoken_lists_survive_erased_commas_without_expanding_unknown_goals() {
        let names = [
            "GitHub",
            "YouTube",
            "ChatGPT",
            "Google Docs",
            "Google Drive",
            "Wikipedia",
            "Google Chrome",
            "Calendar",
            "Maps",
            "Music",
        ];
        for n in 3..=10 {
            let punctuated = format!("Could you open {}?", names[..n].join(", "));
            let expected = launches(&punctuated).unwrap();
            assert_eq!(expected.len(), n);
            for split in 1..n {
                let spoken = format!(
                    "could you open {} and {}",
                    names[..split].join(" "),
                    names[split..n].join(" ")
                )
                .to_ascii_lowercase();
                assert_eq!(launches(&spoken).as_ref(), Some(&expected), "{spoken}");
                for at in 0..n {
                    let mut altered = names;
                    altered[at] = "unless";
                    let unsafe_list = format!(
                        "open {} and {}",
                        altered[..split].join(" "),
                        altered[split..n].join(" ")
                    );
                    assert_eq!(launches(&unsafe_list), None, "{unsafe_list}");
                }
            }
        }
        for request in [
            "open chrome maps",
            "open Git Hub and github",
            "open gmail if free and Chrome",
            "open notes safari and approve",
            "open Google Docs and Docs",
            "open Maps or Notes and Chrome",
            "open Mail and and Music",
            "open chrome unless you see maps and calendar",
        ] {
            assert!(launches(request).is_none(), "{request}");
        }
    }
    #[test]
    fn partial_lists_cannot_grant_new_authority() {
        for middle in [
            "approve",
            "don't open Mail",
            "type open Notes",
            "send it",
            "press enter",
            "open Mail then quit",
            "open Mail if free",
            "open Mail and cancel",
        ] {
            assert!(launches(&format!("Open Safari, {middle} and open Chrome")).is_none());
        }
        assert!(launches("Open Safari and open Safari").is_none());
        for first in [
            "Notes",
            "do not open Notes",
            "type open Notes",
            "close Notes",
        ] {
            assert!(launches(&format!("{first}, Safari and Music")).is_none());
        }
        for n in 2..=10 {
            let names = [
                "Notes", "Music", "Safari", "Maps", "Calendar", "Finder", "Terminal", "Chrome",
                "Mail", "Photos",
            ];
            let request = format!("Please open {}", names[..n].join(", "));
            assert_eq!(launches(&request).unwrap().len(), n);
            for i in 0..n {
                let mut altered = names;
                altered[i] = "cancel";
                assert!(launches(&format!("Open {}", altered[..n].join(", "))).is_none());
            }
        }
    }
}

//! Coding agents running on this Mac: Claude Code and Codex sessions, read from the transcripts
//! they write as they work. Flash reads them to report on them or to write their next prompt.
use serde_json::Value;
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// Only the end of a transcript matters, and they grow to many megabytes.
const TAIL: u64 = 600_000;
/// Sessions written to within this long are listed.
const RECENT: Duration = Duration::from_secs(24 * 3600);

pub struct Session {
    pub tool: &'static str,
    pub path: PathBuf,
    pub changed: SystemTime,
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && depth > 0 {
            walk(&path, depth - 1, out);
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            out.push(path);
        }
    }
}
/// The most recently active sessions, newest first.
pub fn list(home: &Path) -> Vec<Session> {
    let mut found = vec![];
    for (tool, dir, depth) in [("Claude Code", home.join(".claude/projects"), 1), ("Codex", home.join(".codex/sessions"), 4)] {
        let mut files = vec![];
        walk(&dir, depth, &mut files);
        for path in files {
            let Ok(changed) = fs::metadata(&path).and_then(|m| m.modified()) else { continue };
            if changed.elapsed().is_ok_and(|age| age < RECENT) {
                found.push(Session { tool, path, changed });
            }
        }
    }
    found.sort_by(|a, b| b.changed.cmp(&a.changed));
    found.truncate(8);
    found
}

fn tail(path: &Path) -> String {
    let Ok(mut file) = fs::File::open(path) else { return String::new() };
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = file.seek(SeekFrom::Start(size.saturating_sub(TAIL)));
    let mut bytes = vec![];
    let _ = file.read_to_end(&mut bytes);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    // The first line may be cut in half.
    if size > TAIL { text.split_once('\n').map(|(_, rest)| rest.to_owned()).unwrap_or_default() } else { text }
}
fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| matches!(p["type"].as_str(), Some("text" | "input_text" | "output_text")))
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}
/// Who said what, oldest first, and the folder the agent works in.
pub fn messages(session: &Session) -> (String, Vec<(&'static str, String)>) {
    let (mut folder, mut said) = (String::new(), vec![]);
    for line in tail(&session.path).lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        if let Some(cwd) = v["cwd"].as_str().or(v["payload"]["cwd"].as_str()) {
            folder = cwd.to_owned();
        }
        let (role, content) = if session.tool == "Codex" {
            if v["payload"]["type"] != "message" {
                continue;
            }
            (v["payload"]["role"].as_str().unwrap_or(""), &v["payload"]["content"])
        } else {
            (v["type"].as_str().unwrap_or(""), &v["message"]["content"])
        };
        let who = match role {
            "user" => "Person",
            "assistant" => "Agent",
            _ => continue,
        };
        let text = text_of(content);
        let text = text.trim();
        // Tool results, system notes and injected context are not the conversation.
        if text.is_empty() || text.starts_with('<') || text.starts_with("Caveat:") {
            continue;
        }
        said.push((who, text.to_owned()));
    }
    (folder, said)
}
fn short(text: &str, most: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= most {
        return flat;
    }
    format!("{}…", flat.chars().take(most).collect::<String>())
}
fn age(changed: SystemTime) -> String {
    let secs = changed.elapsed().map(|d| d.as_secs()).unwrap_or(0);
    match secs {
        0..=90 => "working now".into(),
        91..=3599 => format!("quiet for {} min", secs / 60),
        _ => format!("quiet for {} h", secs / 3600),
    }
}
/// A short report on every recent session.
pub fn report(home: &Path) -> String {
    let sessions = list(home);
    if sessions.is_empty() {
        return "No Claude Code or Codex sessions in the last day.".into();
    }
    let mut out = vec![];
    for (n, s) in sessions.iter().enumerate() {
        let (folder, said) = messages(s);
        let project = Path::new(&folder).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let asked = said.iter().rev().find(|(w, _)| *w == "Person").map(|(_, t)| short(t, 160)).unwrap_or_default();
        let last = said.iter().rev().find(|(w, _)| *w == "Agent").map(|(_, t)| short(t, 260)).unwrap_or_default();
        out.push(format!("{}. {} in {project}, {}. Last asked: {asked}. Last said: {last}", n + 1, s.tool, age(s.changed)));
    }
    out.join("\n")
}
/// The recent conversation of one session, picked by number or by a word of its folder.
pub fn read(home: &Path, which: &str) -> String {
    let sessions = list(home);
    let which = which.trim().to_lowercase();
    let pick = which.parse::<usize>().ok().and_then(|n| sessions.get(n.wrapping_sub(1))).or_else(|| {
        sessions.iter().find(|s| messages(s).0.to_lowercase().contains(&which))
    });
    let Some(s) = pick.or(sessions.first()) else { return "No Claude Code or Codex sessions in the last day.".into() };
    let (folder, said) = messages(s);
    let mut lines: Vec<String> = said.iter().rev().take(14).map(|(w, t)| format!("{w}: {}", short(t, 900))).collect();
    lines.reverse();
    format!("{} in {folder}, {}:\n{}", s.tool, age(s.changed), lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_both_kinds_of_transcript() {
        let home = std::env::temp_dir().join(format!("flash-sessions-{}", std::process::id()));
        let claude = home.join(".claude/projects/-Users-me-app");
        let codex = home.join(".codex/sessions/2026/12/17");
        fs::create_dir_all(&claude).unwrap();
        fs::create_dir_all(&codex).unwrap();
        fs::write(
            claude.join("a.jsonl"),
            concat!(
                r#"{"type":"user","cwd":"/Users/me/app","message":{"role":"user","content":"fix the login bug"}}"#, "\n",
                r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"ok"}]}}"#, "\n",
                r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Fixed it, tests pass."}]}}"#, "\n"
            ),
        )
        .unwrap();
        fs::write(
            codex.join("rollout-1.jsonl"),
            concat!(
                r#"{"type":"session_meta","payload":{"cwd":"/Users/me/site"}}"#, "\n",
                r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"make the header blue"}]}}"#, "\n",
                r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Header is blue now."}]}}"#, "\n"
            ),
        )
        .unwrap();
        let report = report(&home);
        assert!(report.contains("Claude Code in app") && report.contains("fix the login bug") && report.contains("Fixed it"), "{report}");
        assert!(report.contains("Codex in site") && report.contains("Header is blue now."), "{report}");
        let one = read(&home, "site");
        assert!(one.contains("Person: make the header blue") && one.contains("Agent: Header is blue now."), "{one}");
        assert!(!read(&home, "app").contains("tool_result"));
        fs::remove_dir_all(&home).unwrap();
    }
}

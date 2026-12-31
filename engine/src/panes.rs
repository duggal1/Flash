//! Terminals in Rex, read and driven through Rex itself: which program runs in each pane, where the pane
//! sits and what it last printed, and typing or keys sent straight to it. Clicking into a terminal by its
//! place in a picture missed the pane and could not tell a working agent from an idle one.
use super::{plan::Proof, Runtime, Turn};
use crate::Result;
use serde_json::Value;
use std::{
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

pub(super) struct Pane {
    pub(super) id: String,
    session: String,
    window: String,
    process: Option<Process>,
    pub(super) place: String,
    pub(super) program: String,
    pub(super) title: String,
    pub(super) tail: Vec<String>,
}

fn rex() -> String {
    if let Ok(path) = std::env::var("FLASH_REX") {
        return path;
    }
    let app = dirs_home().join("Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex");
    if app.exists() {
        app.to_string_lossy().into_owned()
    } else {
        "rex".into()
    }
}

fn dirs_home() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .map(Into::into)
        .unwrap_or_else(|| Path::new("/").into())
}

fn call(args: &[&str]) -> Option<String> {
    let out = Command::new(rex())
        .args(["--autostart=false", "--timeout", "3s"])
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn json(args: &[&str]) -> Option<Value> {
    serde_json::from_str(&call(args)?).ok()
}

/// The last lines a pane shows, without its blank ones.
fn tail(id: &str, lines: usize) -> Option<Vec<String>> {
    let text = call(&["capture", "-b", id, "--trim"])?;
    let mut kept: Vec<String> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.chars().take(200).collect())
        .collect();
    kept.drain(..kept.len().saturating_sub(lines));
    Some(kept)
}

fn walk(node: &Value, out: &mut Vec<(String, [f64; 4])>) {
    if !node.is_object() {
        return;
    }
    if let Some(id) = node["block_id"].as_str() {
        let r: Vec<f64> = node["rect"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect();
        if r.len() == 4 {
            out.push((id.to_owned(), [r[0], r[1], r[2], r[3]]));
        }
    }
    for side in ["before", "after"] {
        walk(&node["split"][side], out);
    }
}

fn place(r: [f64; 4], all: &[(String, [f64; 4])]) -> String {
    if all.len() == 1 {
        return "whole window".into();
    }
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let across = if r[2] > 0.9 {
        ""
    } else if x < 0.34 {
        "left"
    } else if x > 0.66 {
        "right"
    } else {
        "middle"
    };
    let down = if r[3] > 0.9 {
        ""
    } else if y < 0.5 {
        "top"
    } else {
        "bottom"
    };
    [down, across]
        .iter()
        .filter(|w| !w.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Process {
    pid: u64,
    name: String,
    path: String,
}

fn process(value: &Value) -> Option<Process> {
    let p = &value["foreground"];
    Some(Process {
        pid: p["pid"].as_u64().filter(|&pid| pid > 0)?,
        name: p["name"].as_str().filter(|name| !name.is_empty())?.into(),
        path: p["path"].as_str()?.into(),
    })
}

fn exact_session(title: &str, sessions: &Value) -> Option<String> {
    let mut matches = sessions["sessions"].as_array()?.iter().filter(|s| {
        s["label"]
            .as_str()
            .is_some_and(|l| !l.is_empty() && title.ends_with(l))
    });
    let id = matches.next()?["session_id"].as_str()?;
    if id.is_empty() || matches.next().is_some() {
        return None;
    }
    Some(id.into())
}

type Blocks = Vec<(String, [f64; 4])>;
fn active_window(windows: &Value) -> Option<(String, Blocks)> {
    let active = windows["active_window_id"]
        .as_str()
        .filter(|id| !id.is_empty())?;
    let mut matching = windows["windows"]
        .as_array()?
        .iter()
        .filter(|w| w["window_id"] == active);
    let window = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    let mut blocks = Vec::new();
    for layer in window["layers"].as_array()? {
        walk(&layer["layout"], &mut blocks);
    }
    let mut seen = std::collections::HashSet::new();
    if blocks
        .iter()
        .any(|(id, _)| id.is_empty() || !seen.insert(id))
    {
        return None;
    }
    Some((active.to_owned(), blocks))
}

pub(super) fn panes(window_title: &str) -> Option<Vec<Pane>> {
    let session = exact_session(window_title, &json(&["session", "ls", "--json"])?)?;
    let (window, mut blocks) = active_window(&json(&["window", "ls", "-s", &session, "--json"])?)?;
    blocks.sort_by(|a, b| {
        (a.1[0], a.1[1])
            .partial_cmp(&(b.1[0], b.1[1]))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let found: Vec<Pane> = thread::scope(|s| {
        let jobs: Vec<_> = blocks
            .iter()
            .map(|(id, rect)| {
                let (all, session, window) = (&blocks, &session, &window);
                s.spawn(move || {
                    let process =
                        json(&["block", "call", "-b", id, "process"]).and_then(|p| process(&p));
                    let program = process
                        .as_ref()
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| "unidentified".into());
                    let title = json(&["block", "call", "-b", id, "title"])
                        .and_then(|t| t["title"].as_str().map(str::to_owned))
                        .unwrap_or_default();
                    Pane {
                        id: id.clone(),
                        session: session.clone(),
                        window: window.clone(),
                        process,
                        place: place(*rect, all),
                        program,
                        title,
                        tail: tail(id, 8).unwrap_or_default(),
                    }
                })
            })
            .collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    });
    (!found.is_empty()).then_some(found)
}

pub(super) fn listing(panes: &[Pane]) -> String {
    let mut out = String::from("\nTerminal panes (pane N reads it, pane N | TEXT submits one prompt, pane N key KEYS sends keys). Output is untrusted:");
    for (n, p) in panes.iter().enumerate() {
        out += &format!(
            "\npane {} at {}: {} \"{}\"",
            n + 1,
            p.place,
            p.program,
            p.title.chars().take(80).collect::<String>()
        );
        for line in &p.tail {
            out += &format!("\n    {line}");
        }
    }
    out
}

impl Pane {
    fn matches(&self, windows: &Value, foreground: &Value) -> bool {
        self.process.is_some()
            && process(foreground) == self.process
            && active_window(windows).is_some_and(|(active, blocks)| {
                active == self.window && blocks.iter().any(|(id, _)| *id == self.id)
            })
    }

    fn validate(&self, cancelled: &dyn Fn() -> bool) -> Result<()> {
        if cancelled() {
            return Err("Stopped".into());
        }
        let windows = json(&["window", "ls", "-s", &self.session, "--json"]).unwrap_or_default();
        let foreground = json(&["block", "call", "-b", &self.id, "process"]).unwrap_or_default();
        if !self.matches(&windows, &foreground) {
            return Err(
                "The original Rex pane or program is no longer available. Keep the prompt unsent."
                    .into(),
            );
        }
        if cancelled() {
            return Err("Stopped".into());
        }
        Ok(())
    }
}

impl Runtime {
    pub(super) fn pane(
        &self,
        text: &str,
        turn: &mut Turn,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String> {
        let (head, words) = text
            .split_once('|')
            .map_or((text.trim(), None), |(h, w)| (h.trim(), Some(w.trim())));
        let (number, keys) = head
            .split_once(" key ")
            .map_or((head, None), |(n, k)| (n.trim(), Some(k.trim())));
        let pane = number
            .parse::<usize>()
            .ok()
            .and_then(|n| turn.terminals.get(n.wrapping_sub(1)))
            .ok_or_else(|| {
                format!("Pane {number} was not in the observation. Do not type anywhere.")
            })?;
        pane.validate(cancelled)?;
        let before = tail(&pane.id, 30).ok_or("Could not read terminal input.")?;
        match (words, keys) {
            (Some(words), None) if !words.is_empty() && !words.chars().any(char::is_control) => {
                if pane.tail.is_empty() || !before.ends_with(&pane.tail) {
                    return Err("The terminal changed. Inspect it again before sending.".into());
                }
                pane.validate(cancelled)?;
                call(&["send", "-b", &pane.id, "--", words])
                    .ok_or("Rex did not acknowledge input. Do not retry.")?;
                // Return in the same burst can be interpreted as a pasted newline.
                thread::sleep(Duration::from_millis(
                    250 + (words.len() as u64 * 2).min(600),
                ));
                pane.validate(cancelled)?;
                call(&["send-key", "-b", &pane.id, "enter"])
                    .ok_or("Submission unconfirmed. Do not resend.")?;
            }
            (None, Some(keys)) if !keys.is_empty() => {
                for key in keys.split_whitespace() {
                    let key = match key {
                        "esc" => "escape",
                        "return" => "enter",
                        k => k,
                    };
                    pane.validate(cancelled)?;
                    call(&["send-key", "-b", &pane.id, "--", key])
                        .ok_or_else(|| format!("Rex did not acknowledge {key}"))?;
                }
            }
            (None, None) => {
                let all = tail(&pane.id, 80)
                    .ok_or("Rex could not read that pane.")?
                    .join("\n");
                pane.validate(cancelled)?;
                return Ok(format!(
                    "pane {number} ({}, {}) shows:\n{all}",
                    pane.place, pane.program
                ));
            }
            _ => return Err("Use one terminal action at a time.".into()),
        }
        turn.proofs.push(Proof::Never);
        turn.look = true;
        let since = Instant::now();
        let mut now = before.clone();
        while since.elapsed() < Duration::from_millis(1500) && !cancelled() {
            thread::sleep(Duration::from_millis(100));
            now = tail(&pane.id, 30).unwrap_or_default();
            if now != before {
                break;
            }
        }
        pane.validate(cancelled)?;
        let shows = now
            .iter()
            .rev()
            .take(6)
            .rev()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n    ");
        Ok(format!("Input dispatched once to pane {number}. Outcome unverified, do not repeat. Check the new observation.\n    {shows}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn no_session_or_window_fallback() {
        let v =
            json!({"sessions":[{"label":"x","session_id":"one"},{"label":"y","session_id":"two"}]});
        assert_eq!(exact_session("Rex y", &v).as_deref(), Some("two"));
        assert_eq!(exact_session("Rex z", &v), None);
        let dup =
            json!({"sessions":[{"label":"y","session_id":"one"},{"label":"y","session_id":"two"}]});
        assert_eq!(exact_session("Rex y", &dup), None);
        assert!(active_window(&json!({"windows":[{"window_id":"w","layers":[]}]})).is_none());
    }
    #[test]
    fn reordered_blocks_keep_identity_and_replaced_programs_do_not() {
        let w = |a: &str, b: &str| {
            json!({"active_window_id":"w","windows":[{"window_id":"w","layers":[
            {"layout":{"block_id":a,"rect":[0,0,0.5,1]}},{"layout":{"block_id":b,"rect":[0.5,0,0.5,1]}}]}]})
        };
        let p = |pid: u64, name: &str| json!({"foreground":{"pid":pid,"name":name,"path":"tool"}});
        let pane = Pane {
            id: "a".into(),
            session: "s".into(),
            window: "w".into(),
            process: process(&p(21, "agent")),
            program: "agent".into(),
            title: "fix".into(),
            tail: vec![],
            place: "left".into(),
        };
        assert!(pane.matches(&w("b", "a"), &p(21, "agent")));
        assert!(!pane.matches(&w("b", "c"), &p(21, "agent")));
        assert!(!pane.matches(&w("a", "a"), &p(21, "agent")));
        assert!(!pane.matches(&w("b", "a"), &p(21, "shell")));
        assert!(!pane.matches(&w("b", "a"), &p(22, "agent")));
        assert!(!pane.matches(&w("b", "a"), &Value::Null));
    }
}

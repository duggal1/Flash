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
    pub(super) place: String,
    pub(super) program: String,
    pub(super) title: String,
    pub(super) tail: Vec<String>,
}

fn rex() -> String {
    if let Ok(path) = std::env::var("FLASH_REX") { return path; }
    let app = dirs_home().join("Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex");
    if app.exists() { app.to_string_lossy().into_owned() } else { "rex".into() }
}

fn dirs_home() -> std::path::PathBuf { std::env::var_os("HOME").map(Into::into).unwrap_or_else(|| Path::new("/").into()) }

fn call(args: &[&str]) -> Option<String> {
    let out = Command::new(rex()).args(["--autostart=false", "--timeout", "3s"]).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn json(args: &[&str]) -> Option<Value> { serde_json::from_str(&call(args)?).ok() }

/// The last lines a pane shows, without its blank ones.
fn tail(id: &str, lines: usize) -> Vec<String> {
    let text = call(&["capture", "-b", id, "--trim"]).unwrap_or_default();
    let mut kept: Vec<String> = text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty())
        .map(|l| l.chars().take(200).collect()).collect();
    kept.drain(..kept.len().saturating_sub(lines));
    kept
}

fn walk(node: &Value, out: &mut Vec<(String, [f64; 4])>) {
    if !node.is_object() { return; }
    if let Some(id) = node["block_id"].as_str() {
        let r: Vec<f64> = node["rect"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
        if r.len() == 4 { out.push((id.to_owned(), [r[0], r[1], r[2], r[3]])); }
    }
    for side in ["before", "after"] { walk(&node["split"][side], out); }
}

fn place(r: [f64; 4], all: &[(String, [f64; 4])]) -> String {
    if all.len() == 1 { return "whole window".into(); }
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let across = if r[2] > 0.9 { "" } else if x < 0.34 { "left" } else if x > 0.66 { "right" } else { "middle" };
    let down = if r[3] > 0.9 { "" } else if y < 0.5 { "top" } else { "bottom" };
    [down, across].iter().filter(|w| !w.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

/// The panes of the Rex window in front, whose title ends with its session's label.
pub(super) fn panes(window_title: &str) -> Option<Vec<Pane>> {
    let sessions = json(&["session", "ls", "--json"])?;
    let list = sessions["sessions"].as_array()?;
    let session = list.iter().find(|s| s["label"].as_str().is_some_and(|l| !l.is_empty() && window_title.ends_with(l)))
        .or(list.first())?["session_id"].as_str()?.to_owned();
    let windows = json(&["window", "ls", "-s", &session, "--json"])?;
    let active = windows["active_window_id"].as_str().unwrap_or_default();
    let window = windows["windows"].as_array()?.iter().find(|w| w["window_id"] == active).or(windows["windows"].as_array()?.first())?;
    let mut blocks = Vec::new();
    for layer in window["layers"].as_array()? { walk(&layer["layout"], &mut blocks); }
    blocks.sort_by(|a, b| (a.1[0], a.1[1]).partial_cmp(&(b.1[0], b.1[1])).unwrap_or(std::cmp::Ordering::Equal));
    let found: Vec<Pane> = thread::scope(|s| {
        let jobs: Vec<_> = blocks.iter().map(|(id, rect)| {
            let all = &blocks;
            s.spawn(move || {
                let process = json(&["block", "call", "-b", id, "process"]).unwrap_or_default();
                let program = process["foreground"]["name"].as_str().or(process["child"]["name"].as_str()).unwrap_or("shell").to_owned();
                let title = json(&["block", "call", "-b", id, "title"]).and_then(|t| t["title"].as_str().map(str::to_owned)).unwrap_or_default();
                Pane { id: id.clone(), place: place(*rect, all), program, title, tail: tail(id, 8) }
            })
        }).collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    });
    (!found.is_empty()).then_some(found)
}

/// The panes as lines for the planner.
pub(super) fn listing(panes: &[Pane]) -> String {
    let mut out = String::from("\nTerminal panes (pane N | TEXT types TEXT there and sends it with Return; pane N key KEYS; pane N reads all of it):");
    for (n, p) in panes.iter().enumerate() {
        // An agent at work says how to interrupt it in its own status line.
        let busy = p.tail.iter().rev().take(3).any(|l| l.to_lowercase().contains("interrupt"));
        let state = if busy { format!(" BUSY: words sent now wait until its work ends; pane {} key escape stops it first", n + 1) } else { String::new() };
        out += &format!("\npane {} at {}: {} \"{}\"{state}", n + 1, p.place, p.program, p.title.chars().take(80).collect::<String>());
        for line in &p.tail { out += &format!("\n    {line}"); }
    }
    out
}

impl Runtime {
    /// `pane N | TEXT`, `pane N key KEYS` or `pane N`.
    pub(super) fn pane(&self, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let title = turn.items.get("title").and_then(Value::as_str).unwrap_or_default().to_owned();
        let panes = panes(&title).ok_or("no Rex terminal can be read, so click into the terminal and type instead")?;
        let (head, words) = text.split_once('|').map_or((text.trim(), None), |(h, w)| (h.trim(), Some(w.trim())));
        let (number, keys) = head.split_once(" key ").map_or((head, None), |(n, k)| (n.trim(), Some(k.trim())));
        let pane = number.parse::<usize>().ok().and_then(|n| panes.get(n.wrapping_sub(1)))
            .ok_or_else(|| format!("there is no pane {number}: there are {}", panes.len()))?;
        let before = tail(&pane.id, 30);
        match (words, keys) {
            (Some(words), _) if !words.is_empty() => {
                // Words left in the box, or a stopped prompt put back there, would go out joined to these.
                for _ in 0..2 { call(&["send-key", "-b", &pane.id, "ctrl+u"]); thread::sleep(Duration::from_millis(80)); }
                call(&["send", "-b", &pane.id, words]).ok_or("Rex did not take the words")?;
                // A program reading a burst of text takes a Return in the same burst for a new line in its box.
                thread::sleep(Duration::from_millis(250 + (words.len() as u64 * 2).min(600)));
                call(&["send-key", "-b", &pane.id, "enter"]).ok_or("Rex did not take Return")?;
            }
            (_, Some(keys)) => {
                for key in keys.split_whitespace() {
                    let key = match key { "esc" => "escape", "return" => "enter", k => k };
                    call(&["send-key", "-b", &pane.id, key]).ok_or_else(|| format!("Rex did not take the key {key}"))?;
                    thread::sleep(Duration::from_millis(60));
                }
            }
            _ => {
                let all = tail(&pane.id, 80).join("\n");
                return Ok(format!("pane {number} ({}, {}) shows:\n{all}", pane.place, pane.program));
            }
        }
        // Seen, not assumed: the pane must answer.
        let since = Instant::now();
        let mut now = before.clone();
        while since.elapsed() < Duration::from_millis(1500) && !cancelled() {
            thread::sleep(Duration::from_millis(120));
            now = tail(&pane.id, 30);
            if now != before { thread::sleep(Duration::from_millis(250)); now = tail(&pane.id, 30); break; }
        }
        let shows = now.iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join("\n    ");
        if now == before {
            turn.proofs.push(Proof::Never);
            return Ok(format!("sent to pane {number}, but it shows nothing new yet:\n    {shows}"));
        }
        turn.proofs.push(Proof::Sure);
        Ok(format!("Flash checked: pane {number} ({}) answered, it now shows:\n    {shows}", pane.program))
    }
}

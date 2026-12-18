//! Local timing records. Never write speech, prompts, screenshots or model replies.
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

struct Trace {
    path: PathBuf,
    active: BTreeSet<u64>,
}
static TRACE: OnceLock<Mutex<Trace>> = OnceLock::new();

pub fn start(root: &Path) -> usize {
    let interrupted = fs::read(root.join("active.json"))
        .ok()
        .and_then(|v| serde_json::from_slice::<BTreeSet<u64>>(&v).ok())
        .unwrap_or_default();
    let count = interrupted.len();
    let _ = TRACE.set(Mutex::new(Trace {
        path: root.to_owned(),
        active: BTreeSet::new(),
    }));
    record(0, "launch", &json!({"interrupted":count}));
    count
}

pub fn event(v: &Value) {
    let kind = v["kind"].as_str().unwrap_or_default();
    if matches!(
        kind,
        "begin"
            | "timing"
            | "step"
            | "end"
            | "error"
            | "drop"
            | "waiting"
            | "audio"
            | "transcript"
            | "missed"
            | "ignored"
            | "permission"
            | "recognizer"
    ) {
        record(
            v["id"].as_u64().unwrap_or_default(),
            kind,
            if kind == "timing" {
                &v["value"]
            } else {
                &Value::Null
            },
        );
    }
}

pub fn record(id: u64, kind: &str, timing: &Value) {
    let Some(mut trace) = TRACE.get().and_then(|t| t.lock().ok()) else {
        return;
    };
    let changed = match kind {
        "begin" => trace.active.insert(id),
        "end" | "error" | "drop" => trace.active.remove(&id),
        "launch" => true,
        _ => false,
    };
    if changed {
        let temp = trace.path.join("active.tmp");
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&temp)
        {
            if serde_json::to_writer(&mut file, &trace.active).is_ok() {
                let _ = fs::rename(temp, trace.path.join("active.json"));
            }
        }
    }
    let path = trace.path.join("timings.jsonl");
    if path.metadata().is_ok_and(|m| m.len() >= 1024 * 1024) {
        let _ = fs::rename(&path, trace.path.join("timings.previous.jsonl"));
    }
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
    {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let _ = writeln!(
            file,
            "{}",
            json!({"ms":ms,"task":id,"event":kind,"timing":timing})
        );
    }
}

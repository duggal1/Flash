#![cfg(feature = "native")]
//! One reply, several steps: every one runs, each control is found again first, and nothing
//! written before a button showed its result lands in the wrong place. It sets HOME, so it is alone.
use flash_engine::{runtime::{Host, Runtime}, Result};
use serde_json::{json, Value};
use std::{fs, os::unix::fs::PermissionsExt, sync::{mpsc, Arc, Mutex}, time::Duration};

const CLAUDE: &str = r#"#!/usr/bin/python3
import sys, json
def send(o): sys.stdout.write(json.dumps(o) + "\n"); sys.stdout.flush()
for raw in sys.stdin:
    m = json.loads(raw)
    if m["type"] == "control_request": continue
    said = m["message"]["content"][-1]["text"]; head = said.split("\n")[0]
    if "New request" not in head: reply = "done"
    elif "by name" in head: reply = "field Name\ntype Ada\nfield Email\ntype ada@example.com\nbutton Save\ndone"
    elif "by place" in head: reply = "click 10 10\ntype Ada\nclick 10 20\ntype ada@example.com\nclick 10 30\ndone"
    elif "blind" in head: reply = "click 10 30\ntype unsafe\nkey return"
    elif "moving" in head: reply = "click 10 10\ntype move\nclick 10 30"
    elif "only focus" in head: reply = "field Name\ndone"
    else: reply = "done"
    send({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": reply}}})
    send({"type": "result", "is_error": False})
"#;

#[derive(Default)]
struct Form { focus: String, name: String, email: String, saved: bool, moved: bool, reads: u64 }
struct Desk(Mutex<Form>, Mutex<mpsc::Sender<Value>>);
impl Host for Desk {
    fn pcm(&self, _: &[f32]) -> f64 { 0. }
    fn emit(&self, v: Value) { let _ = self.1.lock().unwrap().send(v); }
    fn native(&self, c: Value) -> Result<Value> {
        let mut f = self.0.lock().unwrap();
        Ok(match c["cmd"].as_str().unwrap() {
            "read" => {
                f.reads += 1;
                let (n, shift) = (f.reads, if f.moved { 5 } else { 0 });
                let control = |label: &str, y: i64, field: bool| json!({"key":format!("{label} {n}"),"role":if field {"AXTextField"} else {"AXButton"},"label":label,"field":field,"x":10,"y":y + shift});
                json!({"pid":1,"window":2,"app":"Contacts","title":"","time":"","complete":true,"motion":{"major":0,"tick":n},
                    "controls":[control("Name",10,true),control("Email",20,true),control("Save",30,false)],
                    "items":[format!("field \"Name = {}\" 10 10",f.name),format!("field \"Email = {}\" 10 20",f.email),format!("button \"Save\" 10 30"),format!("text \"saved {}\" 1 1",f.saved)]})
            }
            "motion" => json!({"major":0,"tick":0}),
            "reaction" => json!({"changed":true}),
            "press" => {
                let key = c["key"].as_str().unwrap().to_owned();
                // One use, and only from the newest read: an old key means an old list was trusted.
                let (label, read) = key.split_once(' ').unwrap();
                if read.parse::<u64>().unwrap() != f.reads { return Err("stale".into()); }
                if label == "Save" { f.saved = true } else { f.focus = label.into() }
                drop(f); self.emit(json!({"did":format!("press {label}")})); json!({})
            }
            "act" => {
                let text = c["text"].as_str().unwrap_or_default().to_owned();
                if c["verb"] == "type" {
                    if text == "move" { f.moved = true }
                    if f.focus == "Name" { f.name += &text } else { f.email += &text }
                }
                drop(f); self.emit(json!({"did":format!("{} {text}", c["verb"].as_str().unwrap())})); json!({"note":""})
            }
            "spot" | "permissions" => json!({}),
            _ => json!(true),
        })
    }
}

#[test]
fn every_step_of_one_reply_runs_and_stays_checked() {
    let home = std::env::temp_dir().join(format!("flash-chain-{}", std::process::id()));
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("claude"), CLAUDE).unwrap();
    fs::set_permissions(bin.join("claude"), fs::Permissions::from_mode(0o755)).unwrap();
    std::env::set_var("HOME", &home);
    let (tx, rx) = mpsc::channel();
    let desk = Arc::new(Desk(Mutex::default(), Mutex::new(tx)));
    let app = Runtime::new(desk.clone(), home.clone());
    app.configure("haiku".into(), "Brief.".into(), false).unwrap();
    app.warm();
    while rx.recv_timeout(Duration::from_secs(10)).unwrap()["kind"] != "brain" {}
    let run = |words: &str| {
        *desk.0.lock().unwrap() = Form::default();
        app.hear(words).unwrap();
        let mut did = Vec::new();
        loop {
            let e = rx.recv_timeout(Duration::from_secs(10)).expect(words);
            if let Some(what) = e["did"].as_str() { did.push(what.to_owned()); }
            if let Some(kind @ ("end" | "error")) = e["kind"].as_str() { return (did, format!("{kind} {}", e["value"].as_str().unwrap())); }
        }
    };
    let whole = ["press Name", "type Ada", "press Email", "type ada@example.com", "press Save"];
    for words in ["fill the form by name", "fill the form by place"] {
        let (did, end) = run(words);
        assert_eq!((did, end.as_str()), (whole.map(str::to_owned).to_vec(), "end Done"), "{words}");
        assert!(desk.0.lock().unwrap().saved);
    }
    // A button alone may change everything, so the words written after it wait.
    let (did, _) = run("save blind please");
    assert_eq!(did, ["press Save"]);
    // The layout moved under the reply: the old place is never pressed.
    let (did, end) = run("fill the moving form");
    assert_eq!(did, ["press Name", "type move"]);
    assert!(end.starts_with("error"), "{end}");
    assert_eq!(run("only focus the name"), (vec!["press Name".to_owned()], "end Done".to_owned()));
    fs::remove_dir_all(home).unwrap();
}

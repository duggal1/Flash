#![cfg(feature = "native")]
//! A slow page in one task never keeps a new request waiting: it is thought about at once, and answered while
//! the other task still holds the mouse and keyboard. It sets HOME, so it is alone.
use flash_engine::{runtime::{Host, Runtime}, Result};
use serde_json::{json, Value};
use std::{fs, os::unix::fs::PermissionsExt, sync::{mpsc, Arc, Mutex}, time::{Duration, Instant}};

const CLAUDE: &str = r#"#!/usr/bin/python3
import sys, json
def send(o): sys.stdout.write(json.dumps(o) + "\n"); sys.stdout.flush()
for raw in sys.stdin:
    m = json.loads(raw)
    if m["type"] == "control_request": continue
    said = m["message"]["content"][-1]["text"]; head = said.split("\n")[0]
    reply = "open https://slow.example\ndone" if "slow page" in head and "New request" in head else "talk Tokyo.\ndone" if "capital" in head else "done"
    send({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": reply}}})
    send({"type": "result", "is_error": False})
"#;
const SLOW: Duration = Duration::from_secs(3);

struct Desk(Mutex<mpsc::Sender<Value>>);
impl Host for Desk {
    fn pcm(&self, _: &[f32]) -> f64 { 0. }
    fn emit(&self, v: Value) { let _ = self.0.lock().unwrap().send(v); }
    fn native(&self, c: Value) -> Result<Value> {
        Ok(match c["cmd"].as_str().unwrap() {
            "read" | "read_window" => json!({"pid":1,"window":2,"app":"Finder","title":"Desktop","time":"","complete":true,"motion":{"major":0,"tick":0},"items":[],"controls":[]}),
            "act" => { self.emit(json!({"kind":"opening"})); std::thread::sleep(SLOW); json!({"note":"in front","pid":1,"window":2}) }
            "front_window" => json!([1, 2]),
            "motion" => json!({"major":0,"tick":0}),
            "reaction" => json!({"changed":true}),
            "permissions" => json!({"access":true,"screen":true}),
            "look" | "spot" => json!({}),
            _ => json!(true),
        })
    }
}

#[test]
fn a_new_request_never_waits_for_a_slow_page() {
    let home = std::env::temp_dir().join(format!("flash-busy-{}", std::process::id()));
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("claude"), CLAUDE).unwrap();
    fs::set_permissions(bin.join("claude"), fs::Permissions::from_mode(0o755)).unwrap();
    std::env::set_var("HOME", &home);
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Desk(Mutex::new(tx))), home);
    app.configure("haiku".into(), "Brief.".into(), false).unwrap();
    app.warm();
    let until = |what: &dyn Fn(&Value) -> bool| while !what(&rx.recv_timeout(Duration::from_secs(10)).expect("nothing happened")) {};
    until(&|e| e["kind"] == "brain");
    app.prepare(2);
    std::thread::sleep(Duration::from_millis(500));
    app.hear("Open the slow page").unwrap();
    until(&|e| e["kind"] == "opening");
    let asked = Instant::now();
    app.hear("What is the capital of Japan").unwrap();
    until(&|e| e["kind"] == "delta" && e["value"].as_str().is_some_and(|t| t.contains("Tokyo")));
    let took = asked.elapsed();
    println!("answered after {took:?} while a page took {SLOW:?} to open");
    assert!(took < Duration::from_millis(1000), "it waited for the other task: {took:?}");
}

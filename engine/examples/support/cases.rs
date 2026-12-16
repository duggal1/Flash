//! Execute the release voice command dispatcher with every effect sealed.
use flash_engine::{
    commands,
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    io::BufRead,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
type Resolver = fn(&Value) -> Option<Value>;
struct Sandbox(mpsc::Sender<Value>, Resolver);
impl Host for Sandbox {
    fn emit(&self, e: Value) {
        let _ = self.0.send(e);
    }
    fn native(&self, c: Value) -> Result<Value> {
        let destination = (self.1)(&c);
        self.emit(json!({"kind":"blocked_effect","value":c,"destination":destination}));
        Err("Desktop isolated".into())
    }
    fn pcm(&self, _: &[f32]) -> bool {
        false
    }
}
pub fn run(resolve: Resolver) {
    std::env::remove_var("HOME");
    assert!(flash_engine::planner::locate().is_err());
    for line in std::io::stdin().lock().lines() {
        let row: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let text = row["Spoken request"].as_str().unwrap();
        let (tx, rx) = mpsc::channel();
        let app = Runtime::new(
            Arc::new(Sandbox(tx, resolve)),
            std::env::temp_dir().join(format!("flash-isolated-{}", std::process::id())),
        );
        app.settings(false, 70, false);
        let route = commands::parse(text, false, false);
        let t = Instant::now();
        let error = app.hear(text).err();
        let dispatch_us = t.elapsed().as_micros();
        let mut pending = std::collections::HashSet::new();
        let mut events = Vec::new();
        loop {
            let e = if pending.is_empty() {
                rx.try_recv().ok()
            } else {
                rx.recv_timeout(Duration::from_millis(500)).ok()
            };
            let Some(event) = e else { break };
            let id = event["id"].as_u64().unwrap_or_default();
            match event["kind"].as_str() {
                Some("begin") => {
                    pending.insert(id);
                }
                Some("error" | "end") => {
                    pending.remove(&id);
                }
                _ => (),
            }
            events.push(event);
            if t.elapsed() > Duration::from_secs(1) {
                break;
            }
        }
        println!(
            "{}",
            json!({"case":row["Case"],"domain":row["Domain"],"request":text,"route":format!("{route:?}"),"dispatch_us":dispatch_us,"error":error,"events":events,"unfinished":pending.len(),"verified":false,"oracle":row["Independent check"],"fault":row["Fault variant"]})
        );
        app.stop(None);
    }
}

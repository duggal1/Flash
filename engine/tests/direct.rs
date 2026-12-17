#![cfg(feature = "native")]
use flash_engine::{
    brain::{Brain, CLAUDE},
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::{mpsc, Arc},
    time::Duration,
};

struct Desk(mpsc::Sender<Value>);
impl Host for Desk {
    fn emit(&self, event: Value) {
        self.0.send(event).unwrap();
    }
    fn native(&self, request: Value) -> Result<Value> {
        if request["verb"] == "open" {
            return Err("Window could not be verified".into());
        }
        Ok(json!(true))
    }
    fn pcm(&self, _: &[f32]) -> f64 {
        unreachable!()
    }
}

// A separate integration binary confines HOME to this test process.
#[test]
fn provider_and_local_errors_stay_on_the_original_path() {
    let root = std::env::temp_dir().join(format!("flash-direct-{}", std::process::id()));
    let bin = root.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    std::env::set_var("HOME", &root);
    for (name, body) in [
        (
            "claude",
            r#"echo start >> "$HOME/starts"
while read -r line; do
  echo '{"type":"result","is_error":true,"result":"usage limit"}'
done"#,
        ),
        ("codex", r#"touch "$HOME/switched"; exit 1"#),
    ] {
        let path = bin.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let brain = Arc::new(Brain::default());
    brain.configure(CLAUDE, "").unwrap();
    assert_eq!(brain.warm().unwrap_err(), "Claude: usage limit");
    let error = brain
        .ask(
            &mut brain.mind(),
            "hello",
            None,
            &|| false,
            &mut |_| panic!(),
        )
        .unwrap_err();
    assert_eq!(error, "Claude: usage limit");
    assert_eq!(brain.review(&root, "review", &|| false).unwrap_err(), error);
    assert!(!root.join("switched").exists());

    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Desk(tx)), root.clone());
    app.hear("open Safari").unwrap();
    let next = || rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let start = next();
    assert_eq!(start["value"]["local"], true);
    let timing = next();
    assert_eq!(timing["kind"], "timing");
    let failed = next();
    assert_eq!(failed["id"], start["id"]);
    assert_eq!(failed["kind"], "error");
    assert_eq!(failed["value"], "Window could not be verified");
    assert_eq!(
        fs::read_to_string(root.join("starts"))
            .unwrap()
            .lines()
            .count(),
        3
    );
    // Startup can still be writing the empty reminders file on the task thread.
    let weak = Arc::downgrade(&app);
    drop(app);
    let start = std::time::Instant::now();
    while weak.strong_count() != 0 {
        assert!(start.elapsed() < Duration::from_secs(2));
        std::thread::yield_now();
    }
    fs::remove_dir_all(root).unwrap();
}

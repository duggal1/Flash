#![cfg(feature = "native")]
//! The first rehearsal cannot finish until both Codex processes are running.
//! This executable owns its HOME, so the test never uses a signed-in account.
use flash_engine::brain::{Brain, CLAUDE, CODEX};
use std::{fs, os::unix::fs::PermissionsExt, sync::Arc};

const SERVER: &str = r#"#!/usr/bin/python3
import json, os, pathlib, sys, time
home = pathlib.Path.home()
assert sys.argv[1] == "app-server"
def send(message):
    print(json.dumps(message), flush=True)
for raw in sys.stdin:
    message = json.loads(raw)
    params = message.get("params", {})
    if message["method"] == "thread/start":
        assert params["model"] == "gpt-6.1-terra"
        assert params["serviceTier"] == "fast"
        assert params["config"]["model_reasoning_effort"] == "low"
        send({"id": "thread", "result": {"thread": {"id": str(os.getpid())}}})
    if message["method"] == "turn/start":
        assert params["serviceTier"] == "fast"
        assert params["effort"] == "low"
        assert params["threadId"] == str(os.getpid())
        text = params["input"][-1]["text"]
        if "busy provider" in text:
            (home / "retrying").touch(exist_ok=False)
            send({"method":"error","params":{"willRetry":True,"error":{"codexErrorInfo":"rateLimitExceeded"}}})
            time.sleep(3.25)
        if "silent server" in text and not (home / "stalled").exists():
            (home / "stalled").touch()
            time.sleep(5)
            send({"method":"item/agentMessage/delta", "params":{"delta":"late"}})
        if "Rehearsal," in text:
            (home / ("ready-" + str(os.getpid()))).touch(exist_ok=False)
            deadline = time.monotonic() + 3
            while len(list(home.glob("ready-*"))) < 2:
                assert time.monotonic() < deadline, "warmup was serial"
                time.sleep(0.01)
        send({"method":"item/agentMessage/delta", "params":{"delta":"talk Tokyo."}})
        send({"method":"turn/completed", "params":{"turn":{"status":"completed"}}})
"#;

#[test]
fn default_pool_rehearses_two_fast_threads_concurrently_and_reuses_them() {
    let home = std::env::temp_dir().join(format!("flash-terra-{}", std::process::id()));
    let bin = home.join(".local/bin");
    fs::create_dir(&home).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let path = bin.join("codex");
    fs::write(&path, SERVER).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    std::env::set_var("HOME", &home);
    let brain = Arc::new(Brain::default());
    assert_eq!(brain.model(), CODEX);
    brain.warm().unwrap();
    brain.warm().unwrap();
    let rehearsals = fs::read_dir(&home)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name.to_string_lossy().starts_with("ready-"))
        .count();
    assert_eq!(rehearsals, 2);
    let mut first = brain.mind();
    assert_eq!(first.turns(), 1);
    let mut reply = String::new();
    brain
        .ask(&mut first, "Capital of Japan?", None, &|| false, &mut |s| {
            reply.push_str(s)
        })
        .unwrap();
    assert_eq!(reply, "talk Tokyo.");
    assert_eq!(first.turns(), 2);
    brain.release(first);
    let mut delayed = brain.mind();
    let mut reply = String::new();
    brain.ask(&mut delayed, "busy provider", None, &|| false, &mut |s| reply.push_str(s)).unwrap();
    assert_eq!(reply, "talk Tokyo.");
    assert!(home.join("retrying").exists());
    brain.release(delayed);
    let mut request = brain.mind();
    brain.warm().unwrap();
    let mut recovered = String::new();
    brain
        .ask(&mut request, "silent server", None, &|| false, &mut |s| {
            recovered.push_str(s)
        })
        .unwrap();
    assert!(home.join("stalled").is_file());
    assert_eq!(
        recovered, "talk Tokyo.",
        "the silent session must be retired before its late command"
    );
    brain.release(request);
    assert!(!brain.configure(CODEX, "").unwrap());
    assert!(brain.configure(CLAUDE, "").unwrap());
    assert_eq!(brain.model(), CLAUDE);
    drop(brain);
    fs::remove_dir_all(home).unwrap();
}

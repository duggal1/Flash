#![cfg(unix)]
// Isolate this process's Claude search path. No external account or actual desktop.
use flash_engine::planner::Session;
use flash_engine::{Action, Jobs};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};
#[test]
fn concurrent_provider_pipes_and_interrupt() {
    let root = std::env::temp_dir().join(format!("flash-wire-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = root.join(".local/bin");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("claude");
    fs::write(&path,r#"#!/bin/sh
IFS= read -r request
case "$request" in
 *WAIT*) exec sleep 3 ;;
 *WRITE*) printf '%s\n' '{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"S First phrase. "}}}' ;;
 *) printf '%s\n' '{"type":"result","is_error":true,"result":"bad envelope"}'; exit 1 ;;
esac
printf '%s\n' '{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"\nA {\"op\":\"finish\"}"}}}'
printf '%s\n' '{"type":"result","is_error":false,"result":"duplicate"}'
"#).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    std::env::set_var("HOME", &root);
    let pool = Jobs::default();
    let flags = pool.reserve(&[1, 2, 3, 4, 5, 6]).unwrap();
    let now = Instant::now();
    let handles: Vec<_> = flags
        .into_iter()
        .enumerate()
        .map(|(i, cancel)| {
            thread::spawn(move || {
                let p = Session::start("test", None).unwrap();
                let mut answer = String::new();
                let outcome = p.run(if i == 5 { "WAIT" } else { "WRITE" }, false, &cancel, |v| {
                    answer.push_str(v)
                });
                if i == 5 {
                    assert_eq!(outcome.unwrap_err(), "Stopped")
                } else {
                    assert_eq!(outcome.unwrap(), Action::Finish);
                    assert_eq!(answer.trim(), "First phrase.")
                }
            })
        })
        .collect();
    thread::sleep(Duration::from_millis(80));
    pool.stop(Some(6));
    for h in handles {
        h.join().unwrap()
    }
    assert!(now.elapsed() < Duration::from_secs(3));
    let p = Session::start("test", None).unwrap();
    assert!(p
        .run("error", false, &AtomicBool::new(false), |_| {})
        .is_err());
    fs::remove_dir_all(root).unwrap();
}

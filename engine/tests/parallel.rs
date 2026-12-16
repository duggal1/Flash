#![cfg(all(unix, feature = "native"))]
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
struct Recorder(mpsc::Sender<Value>);
impl Host for Recorder {
    fn emit(&self, e: Value) {
        let _ = self.0.send(e);
    }
    fn native(&self, c: Value) -> Result<Value> {
        panic!("no live desktop permitted {c}")
    }
    fn pcm(&self, _: &[f32]) -> bool {
        false
    }
}

#[test]
fn four_independent_workers_join_before_dependent_fifth() {
    let root = std::env::temp_dir().join(format!("flash-dag-{}", std::process::id()));
    let cli = root.join(".local/bin/claude");
    fs::create_dir_all(cli.parent().unwrap()).unwrap();
    std::env::set_var("HOME", &root);
    let goals: Vec<_> = (1..=5)
        .map(|i| json!({"goal":format!("workunit{i}"),"mode":"chat"}))
        .collect();
    let batch = json!({"op":"batch","tasks":goals});
    let route = json!({"type":"result","result":format!("D 5 1 2 3 4\nA {batch}")});
    let finish = json!({"type":"result","result":"S answer\nA {\"op\":\"finish\"}"});
    fs::write(
        &cli,
        format!(
            r#"#!/bin/sh
IFS= read -r req || exit 1
case "$req" in
 *workunit5*) test "$(wc -l < "$HOME/finished")" -eq 4 || exit 2 ;;
 *workunit*) echo x >> "$HOME/started"
  i=0
  while [ "$(wc -l < "$HOME/started")" -lt 4 ]; do
   i=$((i+1)); [ "$i" -lt 100 ] || exit 3
   sleep 0.02
  done
  echo x >> "$HOME/finished" ;;
 *) printf '%s\n' '{route}'; exit 0 ;;
esac
printf '%s\n' '{finish}'
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o700)).unwrap();
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Recorder(tx)), root.clone());
    let start = Instant::now();
    app.hear("Compare the four reports independently and then summarize the results.")
        .unwrap();
    let mut parent = None;
    let mut ended = vec![];
    loop {
        let e = rx.recv_timeout(Duration::from_secs(6)).unwrap();
        assert_ne!(e["kind"], "error", "{e}");
        if e["kind"] == "begin" && parent.is_none() {
            parent = Some(e["id"].clone())
        }
        if e["kind"] == "end" {
            if Some(&e["id"]) == parent.as_ref() {
                break;
            }
            ended.push(e["id"].clone());
        }
    }
    assert_eq!(ended.len(), 5);
    assert_eq!(
        fs::read_to_string(root.join("finished"))
            .unwrap()
            .lines()
            .count(),
        4
    );
    println!("five fixture children finished in {:?}", start.elapsed());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn five_launches_from_one_sentence_do_not_consult_a_planner() {
    struct Desktop(mpsc::Sender<Value>);
    impl Host for Desktop {
        fn emit(&self, e: Value) {
            if e["kind"] == "error" || e["kind"] == "begin" {
                let _ = self.0.send(e);
            }
        }
        fn native(&self, c: Value) -> Result<Value> {
            self.0.send(c).unwrap();
            Ok(json!("Launch requested"))
        }
        fn pcm(&self, _: &[f32]) -> bool {
            false
        }
    }
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Desktop(tx)), std::path::PathBuf::new());
    app.hear("Open Chrome, open Notes, launch Safari, open Gmail and open YouTube.")
        .unwrap();
    let mut calls = vec![];
    let mut ids = std::collections::HashSet::new();
    while calls.len() < 5 {
        let e = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        if e["kind"] == "begin" {
            assert_eq!(e["value"]["mode"], "control");
            assert!(ids.insert(e["id"].as_u64().unwrap()));
        } else {
            assert_eq!(e["cmd"], "direct", "{e}");
            calls.push(e["value"].as_str().unwrap().to_owned());
        }
    }
    assert_eq!(ids.len(), 5);
    calls.sort();
    assert_eq!(
        calls,
        ["Google Chrome", "Notes", "Safari", "gmail", "youtube"]
    );
}

#[test]
fn six_independent_destinations_share_one_utterance() {
    struct Direct(mpsc::Sender<Value>);
    impl Host for Direct {
        fn emit(&self, e: Value) {
            let _ = self.0.send(e);
        }
        fn native(&self, c: Value) -> Result<Value> {
            self.0.send(c).unwrap();
            Ok(json!("Launch requested"))
        }
        fn pcm(&self, _: &[f32]) -> bool {
            false
        }
    }
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Direct(tx)), std::path::PathBuf::new());
    app.settings(false, 70, false);
    let start = Instant::now();
    app.hear("Could you open Chrome, Notes, Safari, Calendar, Maps and Music for me?")
        .unwrap();
    let mut calls = vec![];
    let mut ids = std::collections::HashSet::new();
    let mut done = std::collections::HashSet::new();
    while done.len() < 6 {
        let e = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_ne!(e["kind"], "error", "{e}");
        if e["kind"] == "begin" {
            assert_eq!(e["value"]["mode"], "control", "{e}");
            assert!(ids.insert(e["id"].as_u64().unwrap()));
        } else if e["kind"] == "end" {
            assert!(done.insert(e["id"].as_u64().unwrap()));
        } else if e["cmd"] == "direct" {
            calls.push(e["value"].as_str().unwrap().to_owned());
        }
    }
    assert_eq!(ids, done);
    calls.sort();
    assert_eq!(
        calls,
        [
            "Calendar",
            "Google Chrome",
            "Maps",
            "Music",
            "Notes",
            "Safari"
        ]
    );
    println!("six fixture responses in {:?}", start.elapsed());
}

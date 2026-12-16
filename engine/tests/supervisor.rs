#![cfg(all(unix, feature = "native"))]
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
struct Shell(Mutex<Vec<Value>>, std::path::PathBuf);
impl Host for Shell {
    fn emit(&self, v: Value) {
        self.0.lock().unwrap().push(v)
    }
    fn pcm(&self, _: &[f32]) -> bool {
        true
    }
    fn native(&self, v: Value) -> Result<Value> {
        self.0.lock().unwrap().push(v.clone());
        Ok(match v["cmd"].as_str().unwrap() {
            "choose" => json!(self.1),
            "numbers" | "scene" => {
                json!({"ticket":"window-secret","app":"App","window":"Test","targets":[{"id":5,"role":"AXButton","label":"Save"}]})
            }
            "focus" => json!({"ticket":"draft","name":"Fixture"}),
            "apply" => json!({"verified":true,"note":"Fixture changed"}),
            "direct" => json!("Key sent"),
            _ => json!(true),
        })
    }
}
impl Shell {
    fn wait(&self, f: impl Fn(&[Value]) -> bool) {
        let start = Instant::now();
        loop {
            if f(&self.0.lock().unwrap()) {
                return;
            }
            assert!(
                start.elapsed().as_secs() < 8,
                "Timeout {:?}",
                self.0.lock().unwrap()
            );
            thread::sleep(Duration::from_millis(8))
        }
    }
}
#[test]
fn speech_starts_nine_workers_interrupts_one_and_cancels_the_rest() {
    let path = std::env::temp_dir().join(format!("flash-supervisor-{}", std::process::id()));
    let cli = path.join(".local/bin/claude");
    fs::create_dir_all(cli.parent().unwrap()).unwrap();
    std::env::set_var("HOME", &path);
    let batch = json!({"op":"batch","tasks":[{"mode":"code","agents":5,"goal":"Mars"},{"mode":"chat","goal":"second"},{"mode":"chat","goal":"third"},{"mode":"chat","goal":"fourth"},{"mode":"chat","goal":"fifth"}]});
    let result = json!({"type":"result","result":format!("A {batch}")});
    fs::write(
        &cli,
        format!(
            r#"#!/bin/sh
IFS= read -r request || exit 1
case "$request" in
*BATCH*) echo '{}' ;;
*) echo "worker" >> "$HOME/launched"; exec sleep 15 ;;
esac
"#,
            result
        )
        .replace("echo '", "printf '%s\\n' '"),
    )
    .unwrap();
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o700)).unwrap();
    let sh = Arc::new(Shell(Mutex::default(), path.clone()));
    let app = Runtime::new(sh.clone(), path.clone());
    app.choose().unwrap();
    let start = Instant::now();
    app.hear("BATCH").unwrap();
    sh.wait(|_| {
        fs::read_to_string(path.join("launched"))
            .unwrap_or_default()
            .lines()
            .count()
            >= 9
    });
    println!("Nine fixture workers executing at {:?}", start.elapsed());
    let id =
        sh.0.lock()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "begin" && e["value"]["agent"] == 3)
            .unwrap()["id"]
            .as_u64()
            .unwrap();
    app.hear(&format!("stop task {id}")).unwrap();
    sh.wait(|all| {
        all.iter()
            .any(|e| e["kind"] == "end" && e["id"] == id && e["value"] == "Stopped")
    });
    assert_eq!(
        sh.0.lock()
            .unwrap()
            .iter()
            .filter(|e| e["value"] == "Stopped")
            .count(),
        1
    );
    let stop = Instant::now();
    app.hear("stop").unwrap();
    sh.wait(|all| {
        all.iter()
            .filter(|e| e["kind"] == "end" && e["value"] == "Stopped")
            .count()
            == 9
    });
    println!("Other eight cancelled in {:?}", stop.elapsed());
    app.hear("show numbers").unwrap();
    sh.wait(|all| all.iter().any(|e| e["value"] == "5 Save"));
    app.hear("press number five").unwrap();
    sh.wait(|all| all.iter().any(|e| e["kind"] == "review"));
    let grant =
        sh.0.lock()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "review")
            .unwrap()["value"]["grant"]
            .as_u64()
            .unwrap();
    assert!(app.hear("approve 99999").is_err());
    assert!(!sh.0.lock().unwrap().iter().any(|e| e["cmd"] == "apply"));
    app.hear(&format!("approve {grant}")).unwrap();
    sh.wait(|all| {
        all.iter().any(|e| {
            e["cmd"] == "apply" && e["ticket"] == "window-secret" && e["action"]["id"] == 5
        })
    });
    assert!(app.approve(grant, true).is_err());
    app.hear("press enter").unwrap();
    sh.wait(|all| all.iter().filter(|e| e["kind"] == "review").count() == 2);
    app.hear("stop").unwrap();
    sh.wait(|all| all.iter().filter(|e| e["kind"] == "dismiss").count() == 2);
    assert!(!sh.0.lock().unwrap().iter().any(|e| e["cmd"] == "direct"));
    app.hear("open Gmail").unwrap();
    sh.wait(|all| {
        all.iter()
            .any(|e| e["cmd"] == "direct" && e["value"] == "gmail")
    });
    fs::remove_dir_all(&path).unwrap()
}

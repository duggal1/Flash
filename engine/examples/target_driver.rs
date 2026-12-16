//! Isolated grounding driver. Only the test harness can return a scene
//! or act on a request. No bindings to macOS, no planner or real accounts.
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    io::{self, Write},
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
#[derive(Default)]
struct State {
    scene: Value,
    action: Option<Value>,
}
struct Fixture(mpsc::Sender<Value>, Mutex<State>);
impl Host for Fixture {
    fn emit(&self, e: Value) {
        self.0.send(e).unwrap()
    }
    fn native(&self, c: Value) -> Result<Value> {
        let mut state = self.1.lock().unwrap();
        match c["cmd"].as_str() {
            Some("numbers" | "scene") => Ok(state.scene.clone()),
            Some("clear_numbers") => Ok(Value::Null),
            Some("apply")
                if c["action"]["op"] == "press"
                    && c["ticket"] == state.scene["ticket"]
                    && state.action.is_none() =>
            {
                println!("{c}");
                io::stdout().flush().unwrap();
                let mut receipt = String::new();
                io::stdin().read_line(&mut receipt).unwrap();
                let observed: Value = serde_json::from_str(&receipt).unwrap();
                assert_eq!(observed["ticket"], c["ticket"]);
                assert_eq!(observed["verified"], true);
                state.action = Some(c);
                Ok(json!({"note":"Browser verified","verified":true}))
            }
            _ => Err("Unexpected fixture effect".into()),
        }
    }
    fn pcm(&self, _: &[f32]) -> bool {
        false
    }
}
fn main() {
    let (tx, rx) = mpsc::channel();
    let fixture = Arc::new(Fixture(tx, Mutex::default()));
    let app = Runtime::new(fixture.clone(), std::path::PathBuf::new());
    app.settings(false, 70, false);
    loop {
        let mut line = String::new();
        if io::stdin().read_line(&mut line).unwrap() == 0 {
            break;
        }
        let mut row: Value = serde_json::from_str(&line).unwrap();
        let name = row["label"].as_str().unwrap().to_string();
        let mut scene = row["scene"].take();
        scene["app"] = json!("Isolated");
        scene["window"] = json!("Grid");
        let ticket = scene["ticket"].as_str().unwrap().to_string();
        assert!(!ticket.is_empty());
        *fixture.1.lock().unwrap() = State {
            scene,
            action: None,
        };
        let mut reviews = 0;
        {
            let command = format!("click {name}");
            app.hear(&command).unwrap();
            loop {
                let e = rx.recv_timeout(Duration::from_secs(2)).unwrap();
                match e["kind"].as_str() {
                    Some("review") => {
                        reviews += 1;
                        assert_eq!(reviews, 1);
                        assert!(e["value"]["preview"]
                            .as_str()
                            .unwrap()
                            .ends_with(&format!(" {name}")));
                        app.hear("approve").unwrap();
                    }
                    Some("end") => break,
                    Some("error") => panic!("{e}"),
                    _ => {}
                }
            }
        }
        assert_eq!(reviews, 1);
        assert!(fixture.1.lock().unwrap().action.take().is_some());
        println!("{}", json!({"finished":ticket}));
        io::stdout().flush().unwrap();
    }
}

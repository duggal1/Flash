#![cfg(feature = "native")]
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
#[derive(Default)]
struct Probe(Mutex<Vec<Value>>);
impl Host for Probe {
    fn emit(&self, e: Value) {
        self.0.lock().unwrap().push(e)
    }
    fn native(&self, c: Value) -> Result<Value> {
        assert_eq!(c["cmd"], "silence");
        Ok(Value::Null)
    }
    fn pcm(&self, _: &[f32]) -> bool {
        false
    }
}
#[test]
fn voice_changes_are_local_and_bounded() {
    let probe = Arc::new(Probe::default());
    let app = Runtime::new(probe.clone(), std::path::PathBuf::new());
    app.settings(false, 70, true);
    for (phrase, expected) in [
        ("turn spoken replies off", json!({"spoken":false})),
        ("use the other voice", json!({"male":true})),
        ("turn spoken replies on", json!({"spoken":true})),
        ("use the other voice", json!({"male":false})),
        ("increase noise rejection", json!({"sensitivity":60})),
        ("lower the microphone threshold", json!({"sensitivity":70})),
    ] {
        app.hear(phrase).unwrap();
        let mut events = probe.0.lock().unwrap();
        assert!(
            events
                .iter()
                .any(|e| e["kind"] == "voice_setting" && e["value"] == expected),
            "{phrase}: {events:?}"
        );
        assert!(events.iter().all(|e| e["kind"] != "begin"));
        events.clear();
    }
    for (phrase, limit) in [
        ("increase noise rejection", 0),
        ("lower the microphone threshold", 100),
    ] {
        for _ in 0..14 {
            app.hear(phrase).unwrap()
        }
        let e = probe.0.lock().unwrap();
        assert_eq!(
            e.iter()
                .rev()
                .find(|v| v["kind"] == "voice_setting")
                .unwrap()["value"]["sensitivity"],
            limit
        );
    }
}

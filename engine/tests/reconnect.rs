#![cfg(feature = "native")]
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
struct Fake(mpsc::Sender<Value>);
impl Host for Fake {
    fn native(&self, c: Value) -> Result<Value> {
        self.0.send(c).unwrap();
        Ok(json!(true))
    }
    fn emit(&self, c: Value) {
        self.0.send(c).unwrap()
    }
    fn pcm(&self, _: &[f32]) -> bool {
        true
    }
}
#[test]
#[ignore = "requires FLASH_MODELS"]
fn missing_callbacks_restart_and_mute_cancels_retry() {
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(
        Arc::new(Fake(tx)),
        std::env::var_os("FLASH_MODELS").unwrap().into(),
    );
    app.start_voice("listen".into());
    let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
    while next()["on"] != true {}
    let start = Instant::now();
    loop {
        let event = next();
        assert_ne!(event["value"], true, "Listening before any sample: {event}");
        if event["on"] == true {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(4));
    }
    let start = Instant::now();
    loop {
        assert!(start.elapsed() < Duration::from_secs(2));
        app.audio(&[0.; 512], 16000);
        if let Ok(e) = rx.recv_timeout(Duration::from_millis(20)) {
            if e["kind"] == "mic" && e["value"] == true {
                break;
            }
        }
    }
    // The device started delivering samples, then its route went away.
    let lost = Instant::now();
    loop {
        let event = rx
            .recv_timeout(Duration::from_millis(750).saturating_sub(lost.elapsed()))
            .expect("stalled active input was still marked live after 750 ms");
        if event["on"] == true {
            break;
        }
    }
    app.microphone(false).unwrap();
    while next()["on"] != false {}
    while let Ok(e) = rx.recv_timeout(Duration::from_secs(2)) {
        assert_ne!(e["on"], true)
    }
}

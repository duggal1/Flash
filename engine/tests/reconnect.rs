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
    fn pcm(&self, _: &[f32]) -> f64 {
        0.
    }
}
#[test]
#[ignore = "requires FLASH_MODELS"]
fn microphone_opens_once_and_only_mute_closes_it() {
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(
        Arc::new(Fake(tx)),
        std::env::var_os("FLASH_MODELS").unwrap().into(),
    );
    app.start_voice("listen".into());
    while rx.recv_timeout(Duration::from_secs(5)).unwrap()["on"] != true {}
    // Silence, a dropped block and "stop" are all normal. None of them touches the device.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        app.audio(&[0.; 512], 16000);
        std::thread::sleep(Duration::from_millis(32));
    }
    app.audio(&[], 16000);
    app.stop(None);
    std::thread::sleep(Duration::from_secs(2));
    while let Ok(event) = rx.try_recv() {
        assert_ne!(event["cmd"], "mic", "The microphone was touched: {event}");
        assert!(event["kind"] != "mic" || event["value"] == true, "{event}");
        assert_ne!(event["kind"], "notice", "Nothing needed saying: {event}");
    }
    app.microphone(false).unwrap();
    while rx.recv_timeout(Duration::from_secs(1)).unwrap()["on"] != false {}
}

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

struct Probe(mpsc::Sender<Value>);
impl Host for Probe {
    fn emit(&self, e: Value) {
        let _ = self.0.send(e);
    }
    fn native(&self, c: Value) -> Result<Value> {
        self.emit(c);
        Ok(json!(true))
    }
    fn pcm(&self, _: &[f32]) -> f64 {
        -1.
    }
}
#[test]
#[ignore = "requires local verified models and stop PCM"]
fn capture_before_decoders_preserves_first_command() {
    let bytes = std::fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
    let pcm = std::iter::repeat_n(0., 5120)
        .chain(
            bytes
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes(b.try_into().unwrap())),
        )
        .chain(std::iter::repeat_n(0., 8000))
        .collect::<Vec<_>>();
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(
        Arc::new(Probe(tx)),
        std::env::var_os("FLASH_MODELS").unwrap().into(),
    );
    let start = Instant::now();
    app.start_voice("listen".into());
    let next = || {
        let event = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        if event["kind"] != "level" {
            println!("{:?} {event}", start.elapsed());
        }
        event
    };
    loop {
        let e = next();
        if e["on"] == true {
            break;
        }
        assert_ne!(
            e["value"]["ready"], true,
            "microphone waits for inference {e}"
        );
    }
    println!("mock capture requested in {:?}", start.elapsed());
    std::thread::sleep(Duration::from_millis(3));
    for x in pcm.chunks(160) {
        app.audio(x, 16000);
    }
    let mut transcript = false;
    loop {
        let e = next();
        if e["kind"] == "transcript" {
            assert!(e["value"].as_str().unwrap().eq_ignore_ascii_case("stop"));
            transcript = true;
        }
        if e["value"] == "Stopped" {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(12));
    }
    assert!(transcript);
    app.microphone(false).unwrap();
}

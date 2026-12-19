#![cfg(feature = "native")]
//! Plays a recorded session (FLASH_REPLAY: a recording's person.wav, or mono f32le at RATE Hz) through the real listening path and
//! prints every request with how long after their voice fell silent it was ready.
use flash_engine::{runtime::{Host, Runtime}, Result};
use serde_json::{json, Value};
use std::{sync::{mpsc, Arc, Mutex}, time::{Duration, Instant}};

struct Desk(Mutex<mpsc::Sender<(Instant, Value)>>);
impl Host for Desk {
    fn emit(&self, v: Value) { let _ = self.0.lock().unwrap().send((Instant::now(), v)); }
    fn native(&self, _: Value) -> Result<Value> { Ok(json!({"echo": true})) }
    fn pcm(&self, _: &[f32]) -> f64 { 0. }
}
#[test]
#[ignore = "requires FLASH_REPLAY and FLASH_MODELS"]
fn replay() {
    let var = |k: &str| std::env::var(k).unwrap();
    let bytes = std::fs::read(var("FLASH_REPLAY")).unwrap();
    let (rate, pcm): (usize, Vec<f32>) = if bytes.starts_with(b"RIFF") {
        (u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as usize, bytes[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.).collect())
    } else {
        (var("RATE").parse().unwrap(), bytes.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect())
    };
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Desk(Mutex::new(tx))), var("FLASH_MODELS").into());
    app.start_voice("listen".into());
    while rx.recv_timeout(Duration::from_secs(60)).unwrap().1["value"]["ready"] != true {}
    app.microphone(true).unwrap();
    let start = Instant::now();
    let speed: f64 = std::env::var("SPEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1.);
    for (i, block) in pcm.chunks(rate / 50).enumerate() {
        let due = start + Duration::from_secs_f64(i as f64 * 0.02 / speed);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        app.audio(block, rate as i32);
        for (at, e) in rx.try_iter() {
            if matches!(e["kind"].as_str(), Some("transcript" | "missed")) {
                println!("{:6.1} {} {}", at.duration_since(start).as_secs_f64() * speed, e["kind"], e["value"]);
            }
        }
    }
}

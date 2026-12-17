#![cfg(all(feature = "native", unix))]
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
struct Device(mpsc::Sender<Value>);
impl Host for Device {
    fn emit(&self, e: Value) {
        let _ = self.0.send(e);
    }
    fn native(&self, c: Value) -> Result<Value> {
        match c["cmd"].as_str() {
            Some("mic") => {
                self.0.send(c).unwrap();
                Ok(json!(true))
            }
            Some("silence" | "hide") => Ok(json!(true)),
            _ => Err("No real desktop in test".into()),
        }
    }
    fn pcm(&self, _: &[f32]) -> f64 {
        0.
    }
}
#[test]
#[ignore = "Requires a 16 kHz mono f32le Stop recording and downloaded model"]
fn pcm_reaches_stop_without_a_webview() {
    let root = std::env::temp_dir().join(format!("flash-audio-{}", std::process::id()));
    let model = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let bytes = fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
    let audio: Vec<_> = std::iter::repeat_n(0., 3200)
        .chain(
            bytes
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes(c.try_into().unwrap())),
        )
        .chain(std::iter::repeat_n(0., 8000))
        .collect();
    fs::create_dir_all(root.join("listen")).unwrap();
    let mut files: Vec<Value> = serde_json::from_str(include_str!("../models.json")).unwrap();
    files.extend(serde_json::from_str::<Vec<Value>>(include_str!("../nemotron.json")).unwrap());
    for file in files.iter().filter(|f| f["role"] == "listen") {
        let name = file["url"].as_str().unwrap().rsplit('/').next().unwrap();
        let source = model.join("listen").join(name);
        let dest = root.join("listen").join(name);
        fs::hard_link(&source, &dest)
            .or_else(|_| fs::copy(&source, &dest).map(|_| ()))
            .unwrap();
    }
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Device(tx)), root.clone());
    app.start_voice("listen".into());
    loop {
        let e = rx.recv_timeout(Duration::from_secs(90)).unwrap();
        assert!(e["value"]["error"].is_null(), "{e}");
        if e["on"] == true {
            let start = Instant::now();
            loop {
                assert!(start.elapsed() < Duration::from_secs(3));
                app.audio(&[0.; 512], 16000);
                if let Ok(e) = rx.recv_timeout(Duration::from_millis(30)) {
                    if e["kind"] == "mic" && e["value"] == true {
                        break;
                    }
                }
            }
            break;
        }
    }
    if std::env::var_os("FLASH_BENCH_SPEECH").is_some() {
        let mut latencies = vec![];
        for trial in 0..6 {
            let start = Instant::now();
            let mut detector = flash_engine::speech::Detector::default();
            let mut endpoint = None;
            for (i, x) in audio.chunks(512).enumerate() {
                std::thread::sleep(Duration::from_millis(i as u64 * 32).saturating_sub(start.elapsed()));
                if matches!(detector.feed(x, 16000, 0.7).0, flash_engine::speech::Edge::End) {
                    endpoint = Some(Instant::now());
                }
                app.audio(x, 16000);
                if endpoint.is_some() { break; }
            }
            let endpoint = endpoint.unwrap();
            loop {
                let event = rx.recv_timeout(Duration::from_secs(5)).unwrap();
                if event["kind"] == "transcript" {
                    assert_eq!(event["value"].as_str().unwrap().to_lowercase(), "stop");
                    if trial > 0 { latencies.push(endpoint.elapsed().as_micros()); }
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        latencies.sort();
        println!("endpoint to stop transcript us {latencies:?}");
        app.microphone(false).unwrap();
        return;
    }
    let t = Instant::now();
    for x in audio.chunks(512) {
        app.audio(x, 16000)
    }
    let mut transcript = false;
    loop {
        let e = rx.recv_timeout(Duration::from_secs(90)).unwrap();
        if e["kind"] != "level" {
            println!("{:?} {e}", t.elapsed())
        }
        if e["kind"] == "transcript" {
            transcript = e["value"]
                .as_str()
                .unwrap()
                .trim()
                .eq_ignore_ascii_case("stop");
            assert!(transcript)
        }
        if e["kind"] == "notice" && e["value"] == "Stopped" {
            break;
        }
    }
    assert!(transcript);
    app.microphone(false).unwrap();
    fs::remove_dir_all(root).unwrap();
}

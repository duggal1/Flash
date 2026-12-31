#![cfg(feature = "native")]
//! Someone speaks while Flash is talking, fed at microphone pace through the real recognizer.
//! Measures speech onset and word end to the host's silence request. No speaker is attached.
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

struct Desk(Mutex<mpsc::Sender<(Instant, Value)>>);
impl Host for Desk {
    fn emit(&self, v: Value) {
        let _ = self.0.lock().unwrap().send((Instant::now(), v));
    }
    fn native(&self, c: Value) -> Result<Value> {
        let _ = self
            .0
            .lock()
            .unwrap()
            .send((Instant::now(), json!({"native": c["cmd"]})));
        Ok(match c["cmd"].as_str().unwrap_or_default() {
            "mic" => json!({"echo": true}),
            "read" => {
                json!({"app":"Finder","title":"","time":"","items":["button \"Send\" 900 900"],"pid":7,"window":9})
            }
            "permissions" => json!({"access":true,"screen":true,"mic":true}),
            _ => json!(true),
        })
    }
    fn pcm(&self, _: &[f32]) -> f64 {
        30.
    }
}

#[test]
#[ignore = "requires both models in FLASH_MODELS and the recorded word in FLASH_STOP_PCM"]
fn the_first_word_silences_flash() {
    let models = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    // No planner here: only hearing is on trial.
    std::env::set_var("HOME", std::env::temp_dir());
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Desk(Mutex::new(tx))), models);
    let until = |want: &dyn Fn(&Value) -> bool| loop {
        let (at, e) = rx.recv_timeout(Duration::from_secs(60)).expect("timed out");
        if want(&e) { return at; }
    };
    for role in ["listen", "speak"] {
        app.start_voice(role.into());
        until(&|e| e["kind"] == role && e["value"]["ready"] == true);
    }
    app.microphone(true).unwrap();
    let word: Vec<f32> = fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap()
        .chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
    let offset = |samples: usize| Duration::from_secs_f64(samples as f64 / 16000.);
    let onset = offset(8000 + word.iter().position(|s| s.abs() > 0.02).unwrap());
    let end = offset(8000 + word.iter().rposition(|s| s.abs() > 0.02).unwrap());
    let audio: Vec<f32> = std::iter::repeat_n(0.0005, 8000)
        .chain(word).chain(std::iter::repeat_n(0.0005, 16000)).collect();
    for frames in [160, 512] {
        let mut from_onset = vec![];
        let mut from_end = vec![];
        for _ in 0..8 {
            app.speak(0, "The weather today is sunny with a light wind from the west.");
            until(&|e| e["value"]["first_pcm_ms"].is_u64());
            while rx.try_recv().is_ok() {}
            let start = Instant::now();
            let mut captured = 0;
            for block in audio.chunks(frames) {
                // The microphone cannot deliver samples until the whole block has arrived.
                captured += block.len();
                std::thread::sleep((start + offset(captured)).saturating_duration_since(Instant::now()));
                app.audio(block, 16000);
            }
            let muted = until(&|e| e["native"] == "silence");
            assert!(muted >= start + onset, "silence requested before speech");
            from_onset.push((muted - (start + onset)).as_millis());
            from_end.push(muted.saturating_duration_since(start + end).as_millis());
            std::thread::sleep(Duration::from_millis(300));
        }
        from_onset.sort();
        from_end.sort();
        println!("{frames} frames to silence request, ms from onset {from_onset:?}, from end {from_end:?}");
        assert!(from_end.iter().all(|&ms| ms < 600));
    }
}

#[test]
#[ignore = "requires local Nemotron and the recorded stop fixture"]
fn repeated_commands_survive_gaps_and_short_pauses() {
    std::env::set_var("HOME", std::env::temp_dir());
    let models = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Desk(Mutex::new(tx))), models);
    app.start_voice("listen".into());
    let next = || {
        rx.recv_timeout(Duration::from_secs(30))
            .expect("listener stalled")
            .1
    };
    while next()["value"]["ready"] != true {}
    app.microphone(true).unwrap();
    let bytes = fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
    let word: Vec<_> = bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let loud = |s: &f32| s.abs() > 0.002;
    let speech = &word[word.iter().position(loud).unwrap()..=word.iter().rposition(loud).unwrap()];
    let feed = |samples: &[f32]| app.audio(samples, 16000);
    let transcript = || loop {
        let event = next();
        assert_ne!(event["kind"], "missed", "{event}");
        if event["kind"] == "transcript" {
            break event["value"].as_str().unwrap().to_lowercase();
        }
    };
    feed(&[]);
    feed(&[0.; 512]);
    while next()["kind"] != "missed" {}
    feed(&[0.; 8000]);
    feed(speech);
    feed(&[0.; 2400]);
    feed(speech);
    feed(&[0.; 16000]);
    let pair = transcript();
    println!("150 ms pause: {pair}");
    assert_eq!(pair.matches("stop").count(), 2);
    for round in 0..100 {
        feed(&[0.; 8000]);
        feed(&word);
        feed(&[0.; 16000]);
        assert_eq!(transcript().trim_end_matches('.'), "stop", "round {round}");
    }
}

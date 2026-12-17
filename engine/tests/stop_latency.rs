#![cfg(feature = "native")]
//! A spoken "stop" during work, fed at microphone pace through the real recognizer. Measures
//! from the end of the spoken word to the halt reaching the desktop, against the moment the
//! end-of-speech transcript arrives (the only trigger before the rebuild).
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

/// A planner that keeps a task busy until it is interrupted.
const CLAUDE: &str = r#"#!/usr/bin/python3
import sys, json, select
def send(o): sys.stdout.write(json.dumps(o) + "\n"); sys.stdout.flush()
for raw in sys.stdin:
    m = json.loads(raw)
    if m["type"] == "control_request":
        send({"type": "result", "is_error": True, "subtype": "interrupted"}); continue
    if "Get ready" in m["message"]["content"][-1]["text"]:
        send({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": "done"}}}); send({"type": "result"}); continue
    while not select.select([sys.stdin], [], [], 0.02)[0]:
        send({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": " "}}})
"#;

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
        0.
    }
}

#[test]
#[ignore = "requires Nemotron in FLASH_MODELS and the recorded stop in FLASH_STOP_PCM"]
fn spoken_stop_halts_before_the_sentence_ends() {
    let home = std::env::temp_dir().join(format!("flash-stop-{}", std::process::id()));
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("claude"), CLAUDE).unwrap();
    fs::set_permissions(bin.join("claude"), fs::Permissions::from_mode(0o755)).unwrap();
    std::env::set_var("HOME", &home);
    let models = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Desk(Mutex::new(tx))), models);
    app.configure("haiku".into(), "Brief.".into(), true)
        .unwrap();
    app.start_voice("listen".into());
    let until = |want: &dyn Fn(&Value) -> bool| loop {
        let (at, e) = rx.recv_timeout(Duration::from_secs(60)).expect("timed out");
        if want(&e) {
            return at;
        }
    };
    until(&|e| e["kind"] == "listen" && e["value"]["ready"] == true);
    app.microphone(true).unwrap();
    let bytes = fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
    let word: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    // The spoken word ends at its last sample louder than the room.
    let last_loud = word
        .iter()
        .rposition(|s| s.abs() > 0.02)
        .unwrap_or(word.len());
    let rounds: usize = std::env::var("ROUNDS")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(10);
    let (mut early, mut endpoint) = (Vec::new(), Vec::new());
    for round in 0..rounds {
        app.hear(&format!("keep working on thing {round}")).unwrap();
        until(&|e| e["kind"] == "begin");
        std::thread::sleep(Duration::from_millis(300));
        while rx.try_recv().is_ok() {}
        // Room tone, the word, then silence, in 512-sample blocks at real time.
        let audio: Vec<f32> = std::iter::repeat_n(0.0005, 8000)
            .chain(word.iter().copied())
            .chain(std::iter::repeat_n(0.0005, 40000))
            .collect();
        let spoken_end = 8000 + last_loud;
        let start = Instant::now();
        let mut said_at = None;
        for (i, block) in audio.chunks(512).enumerate() {
            let due = start + Duration::from_secs_f64((i * 512) as f64 / 16000.);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            app.audio(block, 16000);
            if said_at.is_none() && (i + 1) * 512 >= spoken_end {
                said_at = Some(Instant::now());
            }
        }
        let said = said_at.unwrap();
        let (mut halted, mut transcript, mut ended) = (None, None, false);
        let deadline = Instant::now() + Duration::from_secs(5);
        while (halted.is_none() || transcript.is_none() || !ended) && Instant::now() < deadline {
            let Ok((at, e)) = rx.recv_timeout(Duration::from_millis(100)) else {
                continue;
            };
            ended |= e["kind"] == "end";
            if std::env::var_os("FLASH_TEST_TRACE").is_some() && e["kind"] != "level" {
                eprintln!(
                    "  {:>5.0} ms {e}",
                    (at.max(said) - said).as_secs_f64() * 1000.
                        - (said.max(at) - at).as_secs_f64() * 1000.
                );
            }
            if e["native"] == "halt" && halted.is_none() {
                halted = Some(at);
            }
            if e["kind"] == "transcript" {
                assert_eq!(
                    e["value"]
                        .as_str()
                        .unwrap()
                        .trim_end_matches('.')
                        .to_lowercase(),
                    "stop"
                );
                transcript = Some(at);
            }
        }
        let ms = |t: Option<Instant>| {
            t.map(|t| {
                t.saturating_duration_since(said).as_secs_f64() * 1000.
                    - if t < said {
                        said.duration_since(t).as_secs_f64() * 1000.
                    } else {
                        0.
                    }
            })
        };
        let (Some(h), Some(t)) = (ms(halted), ms(transcript)) else {
            panic!("round {round}: halted {halted:?} transcript {transcript:?}")
        };
        println!("round {round}: halt {h:.0} ms, end-of-speech transcript {t:.0} ms after the word ended");
        early.push(h);
        endpoint.push(t);
        assert!(ended, "the task ended");
    }
    let median = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let (h, t) = (median(&mut early), median(&mut endpoint));
    println!("median: halt {h:.0} ms (now), transcript {t:.0} ms (the old trigger), n={rounds}");
    assert!(h < t, "the partial stop must beat the endpoint");
}

#[test]
#[ignore = "requires local Nemotron and the recorded stop fixture"]
fn repeated_commands_survive_gaps_and_short_pauses() {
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

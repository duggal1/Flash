#![cfg(feature = "native")]
use flash_engine::voice::{Ear, Voice};
#[test]
#[ignore = "requires the two pinned speech groups in FLASH_MODELS"]
fn warm_both() {
    let root = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let cp = if root.join("listen").is_dir() {
        root.join("listen")
    } else {
        root.clone()
    };
    let voice = if root.join("speak/phonon-31m").is_dir() {
        root.join("speak/phonon-31m")
    } else {
        root
    };
    let a = std::thread::spawn(move || {
        let mut ear = Ear::open(&cp).unwrap();
        let _ = ear.push(&[0.; 512], 16000, true).unwrap();
    });
    let mut voice = Voice::open(&voice).unwrap();
    for speaker in [0, 1] {
        let mut chunks = 0;
        let mut energy = 0.;
        voice
            .run("Ready to listen.", speaker, &mut |pcm| {
                if !pcm.is_empty() {
                    chunks += 1;
                }
                energy += pcm.iter().map(|x| x * x).sum::<f32>();
                true
            })
            .unwrap();
        assert!(chunks > 1 && energy.is_finite() && energy > 0.);
    }
    let mut delivered = 0;
    voice
        .run("Please cancel this.", 0, &mut |pcm| {
            if !pcm.is_empty() {
                delivered += 1;
            }
            delivered == 0
        })
        .unwrap();
    assert_eq!(delivered, 1);
    a.join().unwrap();
}

#[test]
#[ignore = "requires the pinned Phonon files in FLASH_MODELS"]
fn preview_streams_the_chosen_voice_and_stops() {
    use flash_engine::{
        runtime::{Host, Runtime},
        Result,
    };
    use serde_json::{json, Value};
    use std::{
        sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc, Arc, Mutex,
        },
        time::{Duration, Instant},
    };
    // Playback accepts 24 kHz audio no faster than a speaker would.
    struct Speaker(mpsc::Sender<Value>, AtomicUsize, Mutex<Option<Instant>>, AtomicUsize);
    impl Host for Speaker {
        fn emit(&self, v: Value) {
            let _ = self.0.send(v);
        }
        fn native(&self, c: Value) -> Result<Value> {
            if c["cmd"] == "silence" {
                self.3.fetch_add(1, Ordering::AcqRel);
            }
            Ok(json!(true))
        }
        fn pcm(&self, x: &[f32]) -> f64 {
            let start = *self.2.lock().unwrap().get_or_insert_with(Instant::now);
            let queued = self.1.fetch_add(x.len(), Ordering::AcqRel) + x.len();
            (queued as f64 / 24000. - start.elapsed().as_secs_f64()).max(0.)
        }
    }
    let (tx, rx) = mpsc::channel();
    let host = Arc::new(Speaker(tx, AtomicUsize::new(0), Mutex::default(), AtomicUsize::new(0)));
    let root = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let app = Runtime::new(host.clone(), root);
    app.settings("zoey", 70, false).unwrap();
    assert!(app.preview("zoey").is_err(), "Not loaded yet");
    app.start_voice("speak".into());
    let wait = |kind: &str, value: Value| loop {
        let e = rx.recv_timeout(Duration::from_secs(15)).unwrap();
        assert!(e["value"]["error"].is_null(), "{e}");
        if e["kind"] == kind && e["value"] == value {
            return;
        }
    };
    wait("speak", json!({"ready":true}));
    assert!(app.preview("ryan").is_err());
    let asked = Instant::now();
    app.preview("harper").unwrap();
    wait("preview", json!("harper"));
    while host.1.load(Ordering::Acquire) == 0 {
        assert!(asked.elapsed() < Duration::from_secs(2));
        std::thread::sleep(Duration::from_millis(1));
    }
    println!("preview to first audio {:?}", asked.elapsed());
    std::thread::sleep(Duration::from_millis(300));
    let stopped = Instant::now();
    let silenced = host.3.load(Ordering::Acquire);
    app.hush();
    // The speaker drops everything queued at once. Nothing more arrives after it.
    assert_eq!(host.3.load(Ordering::Acquire), silenced + 1, "The speaker was told to stop");
    wait("preview", json!(""));
    println!("stop to silence {:?}", stopped.elapsed());
    assert!(stopped.elapsed() < Duration::from_millis(300));
    let heard = host.1.load(Ordering::Acquire);
    std::thread::sleep(Duration::from_millis(300));
    assert!(heard > 0 && host.1.load(Ordering::Acquire) == heard, "Nothing is queued after a stop");
    *host.2.lock().unwrap() = None;
    host.1.store(0, Ordering::Release);
    app.preview("zoey").unwrap();
    wait("preview", json!(""));
    assert!(host.1.load(Ordering::Acquire) > 48000, "A full sample played");
}

#[test]
#[ignore = "local Nemotron and recorded Stop fixture"]
fn bench_voice_input() {
    use std::time::Instant;

    let root = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let mut ear = Ear::open(&root.join("listen")).unwrap();
    let bytes = std::fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
    let recording: Vec<f32> = std::iter::repeat_n(0., 5120)
        .chain(
            bytes
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes(b.try_into().unwrap())),
        )
        .chain(std::iter::repeat_n(0., 4800))
        .collect();
    for scale in [1, 3] {
        let rate = 16000 * scale;
        let samples: Vec<_> = recording
            .iter()
            .flat_map(|s| std::iter::repeat_n(*s, scale as usize))
            .collect();
        let mut elapsed = Vec::new();
        let mut quiet = Vec::new();
        for trial in 0..6 {
            let start = Instant::now();
            let mut partial = false;
            for x in samples.chunks(512) {
                partial |= ear.push(x, rate, false).unwrap().is_some();
            }
            assert!(partial);
            assert!(ear
                .push(&[], rate, true)
                .unwrap()
                .unwrap()
                .eq_ignore_ascii_case("stop"));
            if trial != 0 {
                elapsed.push(start.elapsed().as_micros());
            }
            let start = Instant::now();
            for _ in 0..(rate / 512 / 2) {
                assert!(ear.push(&[0.; 512], rate, false).unwrap().is_none());
            }
            if trial != 0 {
                quiet.push(start.elapsed().as_micros());
            }
            ear.reset().unwrap();
        }
        elapsed.sort();
        quiet.sort();
        println!("{rate} Hz recorded stop us {elapsed:?}, sub-interval silence us {quiet:?}");
    }
}

#[test]
#[ignore = "local Nemotron and recorded Stop fixture"]
fn buffered_audio_cannot_cross_reset_or_rate_change() {
    let root = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let mut ear = Ear::open(&root.join("listen")).unwrap();
    let bytes = std::fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
    let pcm: Vec<_> = bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    for reset in [true, false] {
        for frame in pcm.chunks(512) {
            ear.push(frame, 16000, false).unwrap();
        }
        if reset {
            ear.reset().unwrap();
        } else {
            assert!(ear.push(&[0.; 512], 48000, false).is_err());
        }
        assert_eq!(ear.push(&[0.; 512], 48000, false).unwrap(), None);
        assert_eq!(ear.push(&[], 16000, true).unwrap(), None);
    }
}

/// Synthesizes directly into a memory buffer. No output device or desktop host.
#[test]
#[ignore = "requires Phonon and Nemotron"]
fn conversation_does_not_trigger_controls() {
    use flash_engine::control;
    let root = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let mut ear = Ear::open(&root.join("listen")).unwrap();
    let mut voice = Voice::open(&root.join("speak/phonon-31m")).unwrap();
    for speaker in [0, 1] {
        for phrase in [
            "The store closes early today.",
            "I left my coat by the door.",
            "Has the proposal been approved?",
            "Where is the nearest station?",
        ] {
            let mut samples = vec![0.; 7200];
            voice.run(phrase, speaker, &mut |block| {
                samples.extend_from_slice(block);
                true
            }).unwrap();
            samples.extend_from_slice(&[0.; 6000]);
            for block in samples.chunks(512) {
                if let Some(text) = ear.push(block, 24000, false).unwrap() {
                    assert!(!matches!(control::word(&text), Some(control::Word::Stop | control::Word::Hush)),
                            "Interrupted on {text:?} in {phrase:?}");
                }
            }
            let text = ear.push(&[], 24000, true).unwrap().expect("missing speech");
            eprintln!("{speaker} {phrase} -> {text}");
            assert_eq!(control::word(&text), None, "{phrase} became {text}");
        }
    }
}

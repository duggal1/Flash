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

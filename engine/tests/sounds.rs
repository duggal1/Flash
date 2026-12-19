#![cfg(feature = "native")]
//! A sound taught through the real runtime: microphone blocks in, `sounds.txt` written, and every later
//! snap reaching the planner as their words `(sound snap)`. Nothing else is taken for it.
use flash_engine::{runtime::{Host, Runtime}, Result};
use serde_json::{json, Value};
use std::{sync::{mpsc, Arc, Mutex}, time::Duration};

struct Desk(Mutex<mpsc::Sender<Value>>);
impl Host for Desk {
    fn emit(&self, e: Value) { let _ = self.0.lock().unwrap().send(e); }
    fn native(&self, _: Value) -> Result<Value> { Ok(json!(true)) }
    fn pcm(&self, _: &[f32]) -> f64 { -1. }
}

fn noise(seed: &mut u64) -> f32 { *seed ^= *seed << 13; *seed ^= *seed >> 7; *seed ^= *seed << 17; (*seed % 20_001) as f32 / 10_000. - 1. }
/// Half a second of a room, with a snap (bright, gone in 10 ms) or a clap (duller, longer) in it.
fn moment(seed: u64, what: &str) -> Vec<f32> {
    let (mut s, mut n, mut prev, mut lp) = (seed, seed ^ 0x9e37, 0., 0.);
    let mut x: Vec<f32> = (0..8000).map(|_| noise(&mut s) * 0.002).collect();
    for i in 0..2400 {
        let v = noise(&mut n);
        let add = match what {
            "snap" => { let hp = v - prev; prev = v; hp * 0.5 * (-(i as f32) / 70.).exp() }
            "clap" => { lp = 0.75 * lp + 0.25 * v; lp * 0.8 * (-(i as f32) / 260.).exp() }
            _ => 0.,
        };
        x[2000 + i] += add;
    }
    x
}
fn play(app: &Arc<Runtime>, x: &[f32]) {
    // 48 kHz like the Mac's microphone, in 10.7 ms blocks.
    let fast: Vec<f32> = x.iter().flat_map(|v| [*v; 3]).collect();
    for block in fast.chunks(512) { app.audio(block, 48_000); }
}
fn named(rx: &mpsc::Receiver<Value>) -> Vec<Value> {
    std::thread::sleep(Duration::from_millis(150));
    rx.try_iter().filter(|e| e["kind"] == "sound").map(|e| e["value"].clone()).collect()
}

#[test]
fn a_snap_taught_once_comes_back_as_a_token_every_time() {
    // The microphone opens only with the recogniser running, so the real models are linked into a
    // throwaway folder: nothing is written where the person's Flash keeps its own.
    let models = std::env::var_os("FLASH_MODELS").map(std::path::PathBuf::from)
        .unwrap_or(std::path::PathBuf::from(std::env::var("HOME").unwrap()).join("Library/Application Support/studio.flash.desktop/Models-v1"));
    if !models.is_dir() { eprintln!("no models at {models:?}, skipped"); return; }
    let root = std::env::temp_dir().join(format!("flash-sound-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    // Only the model folders, read-only: settings, memory and journal stay theirs.
    for name in ["listen", "speak"] { let _ = std::os::unix::fs::symlink(models.join(name), root.join(name)); }
    let start = |tx| {
        let app = Runtime::new(Arc::new(Desk(Mutex::new(tx))), root.clone());
        app.start_voice("listen".into());
        app
    };
    let (tx, rx) = mpsc::channel();
    let app = start(tx);
    while rx.recv_timeout(Duration::from_secs(90)).expect("the recogniser never got ready")["value"]["ready"] != true {}
    app.microphone(true).unwrap();
    assert!(app.hearing());

    // Nothing is learned: a snap is no token.
    play(&app, &moment(1, "snap"));
    assert!(named(&rx).is_empty());

    // Teach it: the runtime waits for the next sharp sound.
    let learner = { let app = app.clone(); std::thread::spawn(move || app.learn_sound("snap", Duration::from_secs(5), &|| false)) };
    std::thread::sleep(Duration::from_millis(100));
    play(&app, &moment(2, "snap"));
    let code = learner.join().unwrap().expect("learned");
    assert_eq!(code.len(), 36, "an 18-byte code");
    let file = std::fs::read_to_string(root.join("sounds.txt")).unwrap();
    assert_eq!(file.trim(), format!("snap {code}"));

    // Every later snap is the token, a clap and silence are not.
    for seed in 10..20 {
        play(&app, &moment(seed, "snap"));
        let got = named(&rx);
        assert_eq!(got.len(), 1, "seed {seed}: {got:?}");
        assert_eq!(got[0]["name"], "snap");
    }
    for seed in 30..35 {
        play(&app, &moment(seed, "clap"));
        assert!(named(&rx).iter().all(|v| v["name"].is_null()), "a clap is not the snap");
    }
    play(&app, &moment(40, "quiet"));
    assert!(named(&rx).is_empty());

    // A paused pill hears nothing, sounds included.
    app.toggle();
    play(&app, &moment(41, "snap"));
    assert!(named(&rx).is_empty(), "paused");
    app.toggle();

    // A new launch remembers it; forgetting it ends it.
    drop(app);
    let (tx, rx) = mpsc::channel();
    let app = start(tx);
    while rx.recv_timeout(Duration::from_secs(90)).expect("the recogniser never got ready")["value"]["ready"] != true {}
    app.microphone(true).unwrap();
    play(&app, &moment(50, "snap"));
    assert_eq!(named(&rx).first().map(|v| v["name"].clone()), Some(json!("snap")));
    app.forget_sound("snap").unwrap();
    play(&app, &moment(51, "snap"));
    assert!(named(&rx).iter().all(|v| v["name"].is_null()));
    assert!(app.forget_sound("snap").is_err());

    // Nothing heard while teaching: an honest failure, not a guess.
    assert!(app.learn_sound("knock", Duration::from_millis(300), &|| false).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

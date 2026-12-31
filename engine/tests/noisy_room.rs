#![cfg(all(feature = "native", unix))]
//! A room that never goes quiet. Every sentence must still end soon after its last word.
//! Real recogniser, recorded speech, made-up noise, real time.
use flash_engine::{runtime::{Host, Runtime}, Result};
use serde_json::{json, Value};
use std::{fs, sync::{mpsc, Arc}, time::{Duration, Instant}};

struct Device(mpsc::Sender<(Instant, Value)>);
impl Host for Device {
    fn emit(&self, e: Value) { let _ = self.0.send((Instant::now(), e)); }
    fn native(&self, c: Value) -> Result<Value> {
        match c["cmd"].as_str() { Some("mic" | "silence" | "hide") => Ok(json!(true)), _ => Err("No real desktop in test".into()) }
    }
    fn pcm(&self, _: &[f32]) -> f64 { 0. }
}

#[test]
#[ignore = "requires WAV, the recordings, and FLASH_MODELS, the downloaded model"]
fn a_sentence_ends_with_its_words_in_a_noisy_room() {
    let root = std::env::temp_dir().join(format!("flash-noisy-{}", std::process::id()));
    fs::create_dir_all(root.join("listen")).unwrap();
    let models = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    for f in fs::read_dir(models.join("listen")).unwrap().flatten() {
        let dest = root.join("listen").join(f.file_name());
        fs::hard_link(f.path(), &dest).or_else(|_| fs::copy(f.path(), &dest).map(|_| ())).unwrap();
    }
    // No planner here: only hearing is on trial.
    std::env::set_var("HOME", &root);
    let wav = std::path::PathBuf::from(std::env::var_os("WAV").unwrap());
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Device(tx)), root.clone());
    app.settings("zoey", 100, false).unwrap();
    app.start_voice("listen".into());
    while rx.recv_timeout(Duration::from_secs(60)).unwrap().1["value"]["ready"] != true {}
    let _ = app.microphone(true);
    // Fan and chatter: smooth noise whose loudness keeps swinging, louder than any quiet floor.
    let (mut seed, mut low, mut n) = (7u32, 0f32, 0usize);
    let mut noise = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        low += 0.08 * (seed as f32 / u32::MAX as f32 * 2. - 1. - low);
        n += 1;
        let t = n as f32 / 16000.;
        low * (0.055 + 0.035 * (t * 5.3).sin() + 0.012 * (t * 17.).sin())
    };
    let mut clock = Instant::now();
    let mut play = |audio: &[f32]| for x in audio.chunks(320) {
        let x: Vec<f32> = x.iter().map(|v| v * 0.5 + noise()).collect();
        app.audio(&x, 16000);
        clock = clock.max(Instant::now() - Duration::from_millis(100)) + Duration::from_millis(20);
        std::thread::sleep(clock.saturating_duration_since(Instant::now()));
    };
    let mut waits = vec![];
    let mut wrong = 0;
    for (id, line) in fs::read_to_string(wav.join("ref.txt")).unwrap().lines().map(|l| l.split_once('|').unwrap()) {
        let bytes = fs::read(wav.join(format!("{id}.wav"))).unwrap();
        // macOS can write JUNK and FLLR chunks before the PCM.
        let mut chunks = &bytes[12..];
        let pcm = loop {
            let len = u32::from_le_bytes(chunks[4..8].try_into().unwrap()) as usize;
            if &chunks[..4] == b"data" { break &chunks[8..8 + len]; }
            chunks = &chunks[8 + len + len % 2..];
        };
        let speech: Vec<f32> = pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.).collect();
        // The last sound of the sentence, not the silence a recording ends with.
        let last = speech.iter().rposition(|v| v.abs() > 0.02).unwrap();
        play(&vec![0.; 24000]);
        while rx.try_recv().is_ok() {}
        play(&speech[..last]);
        let ended = Instant::now();
        play(&vec![0.; 16000 * 5]);
        let events: Vec<_> = rx.try_iter().collect();
        let bounds=events.iter().filter_map(|(_,e)|e["value"]["boundary"].as_str()).collect::<Vec<_>>().join("/");
        let heard: Vec<(Instant, String)> = events.into_iter().filter(|(_, e)| e["kind"] == "transcript").map(|(t, e)| (t, e["value"].as_str().unwrap().to_owned())).collect();
        let wait = heard.last().map_or(9999, |h| h.0.saturating_duration_since(ended).as_millis());
        let text = heard.iter().map(|h| h.1.as_str()).collect::<Vec<_>>().join(" / ");
        let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        wrong += usize::from(plain(&text) != plain(line));
        println!("{wait:>5} ms  {line}  ->  {text} [{bounds}]");
        waits.push(wait);
    }
    waits.sort();
    let median = (waits[(waits.len() - 1) / 2] + waits[waits.len() / 2]) as f64 / 2.;
    println!("median {median} ms, worst {} ms, {wrong} of {} not word for word", waits[waits.len() - 1], waits.len());
    fs::remove_dir_all(&root).unwrap();
    assert!(waits[waits.len() - 1] < 2000, "a sentence was left waiting");
}

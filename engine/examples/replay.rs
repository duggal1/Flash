//! Replay source PCM through the real runtime with a sealed desktop and no provider.
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
struct Sealed(mpsc::Sender<Value>);
impl Host for Sealed {
    fn emit(&self, v: Value) {
        let _ = self.0.send(v);
    }
    fn native(&self, v: Value) -> Result<Value> {
        let _ = self.0.send(v);
        Ok(json!(true))
    }
    fn pcm(&self, _: &[f32]) -> bool {
        true
    }
}
fn main() {
    let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let generated = std::env::args().nth(1).map(|text| {
        let mut voice = flash_engine::voice::Voice::open(&root.join("speak")).unwrap();
        let mut samples = Vec::new();
        voice
            .run(&text, false, &mut |chunk| {
                samples.extend_from_slice(chunk);
                true
            })
            .unwrap();
        assert!(!samples.is_empty());
        (text, samples)
    });
    let corpus = std::env::var_os("WAV").map(PathBuf::from);
    // No account or desktop interaction in this process.
    std::env::remove_var("HOME");
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Sealed(tx)), root);
    app.settings(false, 70, false);
    // A file is not a hardware source. Request a warm start with capture
    // disabled until the first PCM frame can actually be delivered.
    app.configure("haiku".into(), String::new(), false).unwrap();
    let start = Instant::now();
    for role in ["listen", "speak"] {
        app.start_voice(role.into());
    }
    let mut speaker = false;
    let mut listener = false;
    let mut gpu = false;
    let profile = std::env::var("REPLAY_PROFILE").unwrap_or_else(|_| "clean".into());
    assert!(matches!(profile.as_str(), "clean" | "low" | "noise"));
    while !speaker || !listener || !gpu {
        let e = rx.recv_timeout(Duration::from_secs(15)).unwrap();
        assert!(e["value"]["error"].is_null(), "{e}");
        if e["kind"] == "prepared" && e["value"] == "Nemotron" {
            gpu = true
        }
        if e["kind"] == "listen" && e["value"]["ready"] == true {
            listener = true
        }
        assert_ne!(e["on"], true, "Unexpected prewarm capture");
        assert_ne!(e["kind"], "error", "{e}");
        if e["kind"] == "speak" && e["value"]["ready"] == true {
            speaker = true;
        }
    }
    println!(
        "{}",
        json!({"stage":"both","profile":profile,"ms":start.elapsed().as_secs_f64()*1000.})
    );
    let clips = if let Some((text, audio)) = generated {
        vec![("01".to_owned(), text, audio)]
    } else {
        let corpus = corpus.expect("WAV directory or a phrase to synthesize");
        fs::read_to_string(corpus.join("ref.txt"))
            .unwrap()
            .lines()
            .map(|line| {
                let (id, expected) = line.split_once('|').unwrap();
                let bytes = fs::read(corpus.join(format!("{id}.wav"))).unwrap();
                let offset = bytes.windows(4).position(|x| x == b"data").unwrap() + 8;
                let len =
                    u32::from_le_bytes(bytes[offset - 4..offset].try_into().unwrap()) as usize;
                let audio = bytes[offset..offset + len]
                    .chunks_exact(2)
                    .map(|x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32768.)
                    .collect();
                (id.to_owned(), expected.to_owned(), audio)
            })
            .collect()
    };
    app.microphone(true).unwrap();
    for (id, expected, audio) in clips {
        let sample_count = audio.len();
        let mut pcm: Vec<f32> = std::iter::repeat_n(0., 6400)
            .chain(audio)
            .chain(std::iter::repeat_n(0., 9600))
            .collect();
        if profile == "low" {
            for sample in &mut pcm {
                *sample *= 0.06309573;
            }
        }
        if profile == "noise" {
            // Stationary uniform noise across the pre-roll, utterance, and tail.
            // 15 dB SNR against the mean power of the whole source file.
            let power = pcm.iter().map(|v| v * v).sum::<f32>() / sample_count as f32;
            let amplitude = (3.0 * power / 10f32.powf(1.5)).sqrt();
            let mut seed = 0x1234abcd_u32 ^ id.parse::<u32>().unwrap();
            for sample in &mut pcm {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *sample = (*sample + amplitude * (2.0 * seed as f32 / u32::MAX as f32 - 1.0))
                    .clamp(-1.0, 1.0);
            }
        }
        let t = Instant::now();
        let mut transcripts = vec![];
        for (n, x) in pcm.chunks(320).enumerate() {
            app.audio(x, 16000);
            let next = t + Duration::from_millis((n as u64 + 1) * 20);
            while let Ok(e) = rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                if e["kind"] == "transcript" {
                    transcripts.push(e["value"].as_str().unwrap().to_owned())
                }
                if e["kind"] == "transcript"
                    || e["kind"] == "error"
                    || e["cmd"] == "direct"
                    || e["kind"] == "notice"
                    || e["kind"] == "partial"
                {
                    println!(
                        "{}",
                        json!({"stage":"event","id":id,"ms":t.elapsed().as_secs_f64()*1000.,"event":e})
                    );
                }
            }
        }
        println!(
            "{}",
            json!({"stage":"asr","input_ms":sample_count as f64 / 16.0,"id":id,"expected":expected,"text":transcripts.join(" ")})
        );
    }
    app.microphone(false).unwrap();
}

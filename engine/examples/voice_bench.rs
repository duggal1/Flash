//! Times each stage of the voice path on real models. Prints one JSON object per line.
//! FLASH_MODELS=<Models-v1> cargo run --release --features native --example voice_bench -- <hash|ear|voice> [wav dir]
use flash_engine::{assets, voice::*};
use std::{path::PathBuf, time::Instant};
fn ms(t: Instant) -> f64 {
    (t.elapsed().as_secs_f64() * 1e5).round() / 100.
}
fn main() {
    let root = PathBuf::from(std::env::var_os("FLASH_MODELS").expect("FLASH_MODELS"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("hash") => {
            for role in ["listen", "speak"] {
                let t = Instant::now();
                assets::install(&root, role, |_, _, _| ()).unwrap();
                println!(
                    "{{\"stage\":\"verify\",\"role\":\"{role}\",\"ms\":{}}}",
                    ms(t)
                );
            }
        }
        Some("ear") => {
            let t = Instant::now();
            let mut ear = Ear::open(&root.join("listen")).unwrap();
            println!("{{\"stage\":\"ear_open\",\"ms\":{}}}", ms(t));
            let t = Instant::now();
            ear.push(&[0.; 16000], 16000, true).unwrap();
            println!("{{\"stage\":\"ear_first_push\",\"ms\":{}}}", ms(t));
        }
        Some("voice") => {
            let t = Instant::now();
            let mut voice = Voice::open(&root.join("speak/phonon-31m")).unwrap();
            println!("{{\"stage\":\"voice_open\",\"ms\":{}}}", ms(t));
            for text in [
                "Opening Safari now.",
                "Opening Safari now.",
                "I found three unread messages, and the first one is from your manager.",
            ] {
                let (t, mut first, mut samples) = (Instant::now(), 0., 0usize);
                voice
                    .run(text, 0, &mut |x| {
                        if !x.is_empty() {
                            if samples == 0 {
                                first = ms(t)
                            }
                            samples += x.len()
                        }
                        true
                    })
                    .unwrap();
                let audio = samples as f64 / 24.;
                println!("{{\"stage\":\"voice_say\",\"first_audio_ms\":{first},\"total_ms\":{},\"audio_ms\":{audio:.0},\"rtf\":{:.2}}}", ms(t), ms(t) / audio);
            }
        }
        _ => panic!("choose a stage"),
    }
}

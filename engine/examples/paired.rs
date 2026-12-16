//! Headless paired speech test. Input is the same mono PCM16 16 kHz corpus for both engines.
use flash_engine::{
    assets, commands,
    voice::{Ear, Voice},
    Jobs,
};
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Barrier},
    thread,
    time::Instant,
};
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn main() {
    let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let wav = PathBuf::from(std::env::var_os("WAV").unwrap());
    let start = Instant::now();
    thread::scope(|s| {
        let loaded = Barrier::new(2);
        let jobs = Jobs::default();
        let gate = Arc::new(loaded);
        let other = gate.clone();
        let dir = &root;
        let speaker=s.spawn(move||{
 let folder=assets::install(dir,"speak",|_,_,_|{}).unwrap();
 let verified=ms(start);
 let mut voice=Voice::open(&folder).unwrap();
 println!("{}",json!({"stage":"speak","ready_ms":ms(start),"verify_ms":verified}));
 other.wait();
 for i in 0..3 {
 let t=Instant::now();let mut first=None;let mut samples=0;
 voice.run("Opening Safari now.",false,&mut|x|{if !x.is_empty(){first.get_or_insert(ms(t));samples+=x.len();}true}).unwrap();
 assert!(samples>0);
 println!("{}",json!({"stage":"tts","run":i,"first_ms":first,"total_ms":ms(t),"samples":samples}));
 }
 voice.run("All set.",true,&mut |_|true).unwrap();
 other.wait();
 });
        let folder = assets::install(&root, "listen", |_, _, _| {}).unwrap();
        let verified = ms(start);
        let mut ear = Ear::open(&folder).unwrap();
        println!(
            "{}",
            json!({"stage":"listen","ready_ms":ms(start),"verify_ms":verified})
        );
        gate.wait();
        let ids: Vec<_> = (1..=10).collect();
        let flags = jobs.reserve(&ids).unwrap();
        let workers: Vec<_> = flags
            .into_iter()
            .map(|flag| {
                s.spawn(move || {
                    while !flag.load(std::sync::atomic::Ordering::Acquire) {
                        std::hint::black_box(commands::parse(
                            "could you open Safari",
                            false,
                            false,
                        ));
                        thread::sleep(std::time::Duration::from_millis(10));
                    }
                })
            })
            .collect();
        for line in fs::read_to_string(wav.join("ref.txt")).unwrap().lines() {
            let (id, expected) = line.split_once('|').unwrap();
            let bytes = fs::read(wav.join(format!("{id}.wav"))).unwrap();
            assert_eq!(&bytes[0..4], b"RIFF");
            let fmt = bytes.windows(4).position(|x| x == b"fmt ").unwrap() + 8;
            assert_eq!(&bytes[fmt..fmt + 8], &[1, 0, 1, 0, 128, 62, 0, 0]);
            assert_eq!(bytes[fmt + 14], 16);
            let offset = bytes.windows(4).position(|x| x == b"data").unwrap() + 8;
            let len = u32::from_le_bytes(bytes[offset - 4..offset].try_into().unwrap()) as usize;
            let pcm: Vec<f32> = bytes[offset..offset + len]
                .chunks_exact(2)
                .map(|x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32768.)
                .collect();
            if id == "01" {
                if let Some(path) = std::env::var_os("FLASH_STOP_PCM") {
                    fs::write(
                        path,
                        pcm.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>(),
                    )
                    .unwrap();
                }
            }
            let t = Instant::now();
            let mut partial = None;
            let pad = std::env::var("PAD")
                .ok()
                .and_then(|x| x.parse::<usize>().ok())
                .unwrap_or(0);
            if pad > 0 {
                ear.push(&vec![0.; pad * 16], 16000, false).unwrap();
            }
            for (k, x) in pcm.chunks(320).enumerate() {
                if ear.push(x, 16000, false).unwrap().is_some() {
                    partial.get_or_insert((k * 320 + x.len()) / 16);
                }
            }
            let end = Instant::now();
            let text = ear.push(&[], 16000, true).unwrap().unwrap_or_default();
            let final_ms = ms(end);
            println!(
                "{}",
                json!({"stage":"asr","id":id,"text":text,"expected":expected,"audio_ms":pcm.len()/16,"decode_ms":ms(t),"final_ms":final_ms,"partial_input_ms":partial})
            );
        }
        jobs.stop(None);
        for w in workers {
            w.join().unwrap();
        }
        gate.wait();
        speaker.join().unwrap();
    });
}

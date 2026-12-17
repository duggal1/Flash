//! Checks a recording of what Flash said: every gap where the speaker ran dry, and what Flash's
//! own recognizer hears in each stretch of speech. `listen_back FILE.wav`, with FLASH_MODELS set.
use flash_engine::{assets, voice::Ear};
use std::path::PathBuf;

fn main() {
    let path = std::env::args().nth(1).expect("FILE.wav");
    let bytes = std::fs::read(&path).unwrap();
    let find = |tag: &[u8]| bytes.windows(4).position(|w| w == tag).expect("chunk");
    let fmt = find(b"fmt ") + 8;
    let code = u16::from_le_bytes([bytes[fmt], bytes[fmt + 1]]);
    let rate = u32::from_le_bytes(bytes[fmt + 4..fmt + 8].try_into().unwrap()) as usize;
    let bits = u16::from_le_bytes([bytes[fmt + 14], bytes[fmt + 15]]);
    assert!((code == 3 || code == 0xFFFE) && bits == 32, "float32 only");
    let data = find(b"data") + 8;
    let pcm: Vec<f32> = bytes[data..].chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();

    // Stretches of speech, split where it is quiet for 400 ms.
    let quiet = |x: &f32| x.abs() < 0.003;
    let mut parts: Vec<(usize, usize)> = vec![];
    let (mut start, mut hush) = (None, 0);
    for (i, x) in pcm.iter().enumerate() {
        if quiet(x) {
            hush += 1;
            if hush == rate * 2 / 5 {
                if let Some(s) = start.take() {
                    parts.push((s, i + 1 - hush));
                }
            }
        } else {
            hush = 0;
            start.get_or_insert(i);
        }
    }
    if let Some(s) = start {
        parts.push((s, pcm.len()));
    }
    let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let mut ear = Ear::open(&assets::install(&root, "listen", |_, _, _| {}).unwrap()).unwrap();
    let mut dry = 0;
    for (n, (a, b)) in parts.iter().enumerate() {
        let part = &pcm[*a..*b];
        // A speaker with nothing queued plays exact zeros. Speech never holds 2 ms of them.
        let mut gaps = vec![];
        let mut run = 0;
        for (i, x) in part.iter().enumerate() {
            if *x == 0. {
                run += 1;
            } else {
                if run >= rate / 500 {
                    gaps.push(format!("{:.2}s+{}ms", (a + i - run) as f64 / rate as f64, run * 1000 / rate));
                }
                run = 0;
            }
        }
        dry += gaps.len();
        ear.reset().unwrap();
        let mut heard = String::new();
        let mut padded = part.to_vec();
        padded.extend(vec![0.; rate / 2]);
        let chunks: Vec<_> = padded.chunks(rate / 10).collect();
        for (i, c) in chunks.iter().enumerate() {
            if let Some(t) = ear.push(c, rate as i32, i + 1 == chunks.len()).unwrap() {
                heard = t;
            }
        }
        println!(
            "{{\"part\":{n},\"at\":{:.2},\"seconds\":{:.2},\"dry\":{:?},\"heard\":{:?}}}",
            *a as f64 / rate as f64,
            part.len() as f64 / rate as f64,
            gaps,
            heard.trim()
        );
    }
    println!("{{\"parts\":{},\"dry\":{dry}}}", parts.len());
}

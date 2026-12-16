use flash_engine::{
    speech::{Detector, Edge},
    voice::Ear,
};
use std::{collections::VecDeque, fs, path::PathBuf};
fn main() {
    let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let corpus = PathBuf::from(std::env::var_os("WAV").unwrap());
    let mut ear = Ear::open(&root.join("listen")).unwrap();
    let mut d = Detector::default();
    let mut ring = VecDeque::new();
    let mut active = false;
    let mut samples = Vec::new();
    for line in fs::read_to_string(corpus.join("ref.txt")).unwrap().lines() {
        let (id, expected) = line.split_once('|').unwrap();
        let bytes = fs::read(corpus.join(format!("{id}.wav"))).unwrap();
        let offset = bytes.windows(4).position(|x| x == b"data").unwrap() + 8;
        let len = u32::from_le_bytes(bytes[offset - 4..offset].try_into().unwrap()) as usize;
        let mut pcm: Vec<f32> = std::iter::repeat_n(0., 6400)
            .chain(
                bytes[offset..offset + len]
                    .chunks_exact(2)
                    .map(|x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32768.),
            )
            .chain(std::iter::repeat_n(0., 9600))
            .collect();
        let power = pcm.iter().map(|v| v * v).sum::<f32>() / (len / 2) as f32;
        let amplitude = (3.0 * power / 10f32.powf(1.5)).sqrt();
        let mut seed = 0x1234abcd_u32 ^ id.parse::<u32>().unwrap();
        for sample in &mut pcm {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *sample = (*sample + amplitude * (2.0 * seed as f32 / u32::MAX as f32 - 1.0))
                .clamp(-1.0, 1.0);
        }
        for x in pcm.chunks(320) {
            let (edge, _) = d.feed(x, 16000, 0.7);
            if !active {
                ring.extend(x.iter().copied());
                while ring.len() > 16000 / 3 {
                    ring.pop_front();
                }
                if edge != Edge::Start {
                    continue;
                }
                while ring.len() < 5120 {
                    ring.push_front(0.)
                }
                samples.extend(ring.drain(..));
                active = true;
            } else {
                samples.extend_from_slice(x);
            }
            if edge == Edge::End {
                for delay in [0, 160, 320] {
                    for c in samples.chunks(320) {
                        ear.push(c, 16000, false).unwrap();
                    }
                    let result = ear
                        .push(&vec![0.; delay * 16], 16000, true)
                        .unwrap()
                        .unwrap_or_default();
                    println!("{id} {delay} {expected} -> {result}");
                }
                samples.clear();
                active = false;
            }
        }
    }
}

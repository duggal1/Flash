//! Sounds that are not words: a finger snap, a clap, a knock, a tongue click. One example teaches a
//! sound; after that, every time it is heard it reaches the planner as a token, `(sound snap)`, the
//! way a word would. What the sound means is the planner's business (`remember`), never this file's.
//!
//! Encoder: a sharp sound becomes an 18-byte code: the shape of its spectrum in 16 bands from 400 Hz
//! to 7.5 kHz, how fast it dies away and how long it lasts. Decoder: a streaming ear that finds sharp,
//! short sounds in the microphone and says which learned code each one is closest to, or none.
//! A few thousand multiplies per sound and nothing per quiet block beyond its energy.
use std::f32::consts::PI;

pub const RATE: usize = 16_000;
const FRAME: usize = 160; // 10 ms
const BANDS: usize = 16;
const LEN: usize = BANDS + 2;
/// The spectrum is read over the first 32 ms of the sound.
const WINDOW: usize = 512;
/// It must have died down to this share of its start within 80 ms: speech and music go on.
const SHORT: f32 = 0.12;
/// How alike two codes must be to be one sound.
const SAME: f32 = 0.9;

/// A sound's code, the "binary" kept in `sounds.txt`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Code(pub [i8; LEN]);

impl Code {
    pub fn hex(&self) -> String { self.0.iter().map(|b| format!("{:02x}", *b as u8)).collect() }
    pub fn parse(hex: &str) -> Option<Code> {
        if hex.len() != LEN * 2 { return None; }
        let mut out = [0i8; LEN];
        for (i, b) in out.iter_mut().enumerate() { *b = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()? as i8; }
        Some(Code(out))
    }
    /// 1 is the same sound, 0 nothing alike.
    pub fn likeness(&self, other: &Code) -> f32 {
        let (a, b) = (self.0.map(f32::from), other.0.map(f32::from));
        let dot: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
        let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        dot / (norm(&a) * norm(&b))
    }
}

/// The code of a sound somewhere near the start of `burst` (16 kHz, at least 100 ms).
pub fn encode(burst: &[f32]) -> Code {
    // Everything is measured from the loudest instant, so where it fell in a frame does not matter.
    let peak = burst.iter().take(6 * FRAME).enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).map_or(0, |p| p.0);
    let burst = &burst[peak.saturating_sub(32)..];
    let mut v = [0f32; LEN];
    // The power spectrum of the first 32 ms, Hann windowed, summed into 16 log-spaced bands.
    let n = WINDOW.min(burst.len());
    let edges: Vec<usize> = (0..=BANDS).map(|b| ((400. * (7500f32 / 400.).powf(b as f32 / BANDS as f32)) * WINDOW as f32 / RATE as f32).round() as usize).collect();
    let windowed: Vec<f32> = burst[..n].iter().enumerate().map(|(i, x)| x * (0.5 - 0.5 * (2. * PI * i as f32 / n as f32).cos())).collect();
    for (band, slot) in v.iter_mut().take(BANDS).enumerate() {
        let (lo, hi) = (edges[band], edges[band + 1].max(edges[band] + 1));
        let power: f32 = (lo..hi).map(|k| {
            let w = 2. * PI * k as f32 / WINDOW as f32;
            let (re, im) = windowed.iter().enumerate().fold((0f32, 0f32), |(re, im), (i, x)| (re + x * (w * i as f32).cos(), im - x * (w * i as f32).sin()));
            re * re + im * im
        }).sum::<f32>() / (hi - lo) as f32;
        *slot = power.max(1e-12).ln();
    }
    // Neighbouring bands share a little, so one unlucky band does not decide.
    let raw = v;
    for b in 0..BANDS { v[b] = (raw[b.saturating_sub(1)] + 2. * raw[b] + raw[(b + 1).min(BANDS - 1)]) / 4.; }
    // Only the shape counts, not how loud: the mean goes, the spread is one.
    let mean = v[..BANDS].iter().sum::<f32>() / BANDS as f32;
    let spread = (v[..BANDS].iter().map(|x| (x - mean).powi(2)).sum::<f32>() / BANDS as f32).sqrt().max(1e-3);
    for x in &mut v[..BANDS] { *x = (*x - mean) / spread; }
    // How fast it dies: energy of 10-40 ms over 0-10 ms, and how many 10 ms frames stay above a tenth.
    let energy = |a: usize, b: usize| burst.get(a..b.min(burst.len())).map_or(0., |s| s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32);
    let first = energy(0, FRAME).max(1e-12);
    v[BANDS] = ((energy(FRAME, 4 * FRAME) / first).max(1e-6).ln() / 3.).clamp(-3., 3.);
    let lasting = (0..10).filter(|i| energy(i * FRAME, (i + 1) * FRAME) > first * 0.1).count();
    // How long it lasts tells a snap from a knock as much as its colour does, so it weighs more.
    v[BANDS] *= 2.;
    v[BANDS + 1] = (lasting as f32 - 3.) / 1.2;
    Code(v.map(|x| (x * 40.).round().clamp(-127., 127.) as i8))
}

/// The streaming decoder: feed it the microphone, it hands back the code of each sharp, short sound.
pub struct Ear {
    /// The last 120 ms, so a sound's start is there when it is noticed.
    ring: Vec<f32>,
    floor: f32,
    last: f32,
    /// A sound being collected: its samples so far and its first frame's energy.
    taking: Option<(Vec<f32>, f32)>,
    /// Frames to wait before another sound may start.
    rest: usize,
    /// Resampling to 16 kHz.
    phase: f64,
    frame: Vec<f32>,
}

impl Default for Ear {
    fn default() -> Self { Ear { ring: vec![], floor: 1e-6, last: 0., taking: None, rest: 0, phase: 0., frame: Vec::with_capacity(FRAME) } }
}

impl Ear {
    /// Any rate in, every finished sharp sound out.
    pub fn hear(&mut self, x: &[f32], rate: i32) -> Vec<Code> {
        let mut found = vec![];
        let step = rate.max(1) as f64 / RATE as f64;
        let mut i = self.phase;
        while (i as usize) < x.len() {
            // Averaging over the step keeps what is above 8 kHz from folding down.
            let (a, b) = (i as usize, ((i + step) as usize).clamp(i as usize + 1, x.len()));
            self.frame.push(x[a..b].iter().sum::<f32>() / (b - a) as f32);
            if self.frame.len() == FRAME {
                let frame = std::mem::take(&mut self.frame);
                if let Some(code) = self.frame_in(&frame) { found.push(code); }
                self.frame = frame;
                self.frame.clear();
            }
            i += step;
        }
        self.phase = i - x.len() as f64;
        found
    }

    fn frame_in(&mut self, frame: &[f32]) -> Option<Code> {
        let e = frame.iter().map(|x| x * x).sum::<f32>() / FRAME as f32;
        let mut out = None;
        if let Some((mut taken, start)) = self.taking.take() {
            taken.extend_from_slice(frame);
            if taken.len() < 21 * FRAME {
                self.taking = Some((taken, start));
            } else {
                // A snap is gone by 100 ms and stays gone. Speech, music, alert tones and steady noise do not.
                let level = |a: usize, b: usize| taken[a * FRAME..b * FRAME].iter().map(|x| x * x).sum::<f32>() / ((b - a) * FRAME) as f32;
                if level(11, 14) < start * SHORT && level(14, 21) < start * SHORT / 2. { out = Some(encode(&taken[FRAME..])); }
                self.rest = 8;
            }
        } else if self.rest > 0 {
            self.rest -= 1;
        } else if e > self.floor * 40. && e > 2e-5 && e > self.last * 8. {
            // A sharp start: far above the room and far above the frame before. The frame before is
            // kept, since the sound began somewhere inside this one.
            let before = self.ring[self.ring.len().saturating_sub(FRAME)..].to_vec();
            let mut taken = before;
            taken.resize(FRAME, 0.);
            taken.extend_from_slice(frame);
            self.taking = Some((taken, e));
        }
        // The room's level follows quiet quickly and loud slowly.
        if self.taking.is_none() { self.floor = if e < self.floor { 0.7 * self.floor + 0.3 * e } else { 0.995 * self.floor + 0.005 * e }.max(1e-9); }
        self.last = e;
        self.ring.extend_from_slice(frame);
        if self.ring.len() > 12 * FRAME { self.ring.drain(..self.ring.len() - 12 * FRAME); }
        out
    }
}

/// The learned sound nearest to `code`, if it is near enough and clearly nearer than the next.
pub fn which<'a>(known: &'a [(String, Code)], code: &Code) -> Option<&'a str> {
    let mut scores: Vec<(f32, &str)> = known.iter().map(|(name, c)| (c.likeness(code), name.as_str())).collect();
    scores.sort_by(|a, b| b.0.total_cmp(&a.0));
    let best = scores.first()?;
    let next = scores.iter().find(|s| s.1 != best.1).map_or(-1., |s| s.0);
    (best.0 >= SAME && best.0 - next > 0.05).then_some(best.1)
}

/// `sounds.txt`: one learned example a line, `NAME HEX`. A name may have several examples.
pub fn load(text: &str) -> Vec<(String, Code)> {
    text.lines().filter_map(|l| { let (name, hex) = l.trim().rsplit_once(' ')?; Some((name.trim().to_string(), Code::parse(hex)?)) }).collect()
}
pub fn save(known: &[(String, Code)]) -> String { known.iter().map(|(n, c)| format!("{n} {}\n", c.hex())).collect() }

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A small, repeatable noise source.
    pub struct Noise(pub u64);
    impl Noise {
        pub fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 % 20_001) as f32 / 10_000. - 1. }
    }
    /// Sounds made the way the real ones are: a snap is a bright crack that is gone in 10 ms, a clap a
    /// duller, longer burst, a knock two low tones that ring for 30 ms.
    pub fn snap(seed: u64, loud: f32) -> Vec<f32> {
        let mut n = Noise(seed);
        let mut prev = 0.;
        (0..2400).map(|i| { let x = n.next(); let hp = x - prev; prev = x; hp * loud * (-(i as f32) / 70.).exp() }).collect()
    }
    pub fn clap(seed: u64, loud: f32) -> Vec<f32> {
        let mut n = Noise(seed);
        let mut lp = 0.;
        (0..2400).map(|i| { lp = 0.75 * lp + 0.25 * n.next(); lp * 2. * loud * (-(i as f32) / 260.).exp() }).collect()
    }
    pub fn knock(seed: u64, loud: f32) -> Vec<f32> {
        let mut n = Noise(seed);
        (0..2400).map(|i| { let t = i as f32 / RATE as f32; loud * (-(i as f32) / 480.).exp() * ((2. * PI * 180. * t).sin() + 0.6 * (2. * PI * 410. * t).sin() + 0.05 * n.next()) }).collect()
    }
    /// A voiced vowel: harmonics of 140 Hz with two formants, half a second, soft start.
    pub fn vowel(loud: f32) -> Vec<f32> {
        (0..8000).map(|i| { let t = i as f32 / RATE as f32;
            let s: f32 = (1..30).map(|h| { let f = 140. * h as f32; let g = (-(f - 700.).powi(2) / 2e5).exp() + 0.5 * (-(f - 1200.).powi(2) / 2e5).exp(); g * (2. * PI * f * t).sin() }).sum();
            loud * s * (i as f32 / 480.).min(1.) }).collect()
    }
    /// `sound` placed at `at` samples in a room of steady noise.
    pub fn room(seed: u64, noise: f32, len: usize, sounds: &[(usize, Vec<f32>)]) -> Vec<f32> {
        let mut n = Noise(seed);
        let mut x: Vec<f32> = (0..len).map(|_| n.next() * noise).collect();
        for (at, s) in sounds { for (i, v) in s.iter().enumerate() { if let Some(y) = x.get_mut(at + i) { *y += v; } } }
        x
    }
    fn codes(x: &[f32], rate: i32) -> Vec<Code> {
        let mut ear = Ear::default();
        // Fed in 10.7 ms blocks, like the microphone.
        x.chunks((rate as usize * 512) / 48_000).flat_map(|b| ear.hear(b, rate)).collect()
    }
    fn learn(make: fn(u64, f32) -> Vec<f32>, seed: u64) -> Code {
        let c = codes(&room(seed, 0.002, 16_000, &[(5_000, make(seed, 0.5))]), 16_000);
        assert_eq!(c.len(), 1, "one example is one sound");
        c[0]
    }

    #[test]
    fn a_code_is_eighteen_bytes_and_survives_the_file() {
        let c = learn(snap, 1);
        assert_eq!(c.hex().len(), 36);
        let known = load(&save(&[("snap".into(), c), ("double knock".into(), learn(knock, 2))]));
        assert_eq!(known.len(), 2);
        assert_eq!(known[0], ("snap".into(), c));
        assert_eq!(known[1].0, "double knock");
    }

    #[test]
    fn one_example_teaches_a_snap_and_every_other_snap_is_known() {
        let known = vec![("snap".to_string(), learn(snap, 7))];
        let mut hits = 0;
        for seed in 100..160 {
            let loud = 0.1 + (seed % 7) as f32 * 0.12;
            let noise = [0.0005, 0.002, 0.006][seed as usize % 3];
            let c = codes(&room(seed, noise, 16_000, &[(3_000 + seed as usize * 37, snap(seed, loud))]), 16_000);
            assert_eq!(c.len(), 1, "seed {seed}: one snap is one sound");
            hits += (which(&known, &c[0]) == Some("snap")) as usize;
        }
        assert_eq!(hits, 60, "every snap, quiet or loud, in a quiet or noisy room");
    }

    #[test]
    fn a_clap_or_a_knock_is_never_taken_for_the_snap() {
        let known = vec![("snap".to_string(), learn(snap, 7)), ("knock".to_string(), learn(knock, 8))];
        let (mut claps, mut knocks) = (0, 0);
        for seed in 200..240 {
            for c in codes(&room(seed, 0.002, 16_000, &[(4_000, clap(seed, 0.4))]), 16_000) { assert_ne!(which(&known, &c), Some("snap"), "a clap taken for a snap"); claps += 1; }
            for c in codes(&room(seed, 0.002, 16_000, &[(4_000, knock(seed, 0.4))]), 16_000) {
                assert_ne!(which(&known, &c), Some("snap"), "a knock taken for a snap");
                knocks += (which(&known, &c) == Some("knock")) as usize;
            }
        }
        assert!(claps > 30, "claps are sharp sounds too ({claps})");
        assert_eq!(knocks, 40, "every knock known");
    }

    #[test]
    fn talking_music_and_a_noisy_room_are_not_sounds() {
        let speech: Vec<f32> = [vowel(0.05), vec![0.; 1600], vowel(0.2), vec![0.; 800], vowel(0.6)].concat();
        assert!(codes(&room(3, 0.002, speech.len(), &[(0, speech.clone())]), 16_000).is_empty(), "speech is not a snap");
        let tone: Vec<f32> = (0..32_000).map(|i| 0.4 * (2. * PI * 440. * i as f32 / RATE as f32).sin() * (i as f32 / 160.).min(1.)).collect();
        assert!(codes(&tone, 16_000).is_empty(), "a held note");
        assert!(codes(&room(4, 0.05, 48_000, &[]), 16_000).is_empty(), "loud steady noise");
        assert!(codes(&vec![0.; 16_000], 16_000).is_empty(), "silence");
    }

    #[test]
    fn two_snaps_in_a_row_are_two_and_the_microphone_rate_does_not_matter() {
        let known = vec![("snap".to_string(), learn(snap, 7))];
        let two = room(9, 0.002, 24_000, &[(4_000, snap(11, 0.5)), (11_000, snap(12, 0.5))]);
        let c = codes(&two, 16_000);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|c| which(&known, c) == Some("snap")));
        // The same at 48 kHz: each 16 kHz sample becomes three.
        let fast: Vec<f32> = two.iter().flat_map(|x| [*x; 3]).collect();
        let c = codes(&fast, 48_000);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|c| which(&known, c) == Some("snap")));
    }

    #[test]
    fn nothing_learned_means_nothing_named() {
        let c = codes(&room(5, 0.002, 16_000, &[(4_000, snap(5, 0.5))]), 16_000);
        assert_eq!(which(&[], &c[0]), None);
    }

    /// The Mac's own alert sounds, real recordings: each one taught once is known again in another
    /// room at another loudness, and never taken for another.
    #[test]
    fn real_recorded_sounds_are_told_apart() {
        let dir = std::env::temp_dir().join(format!("flash-sounds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut real = vec![];
        for name in ["Basso", "Blow", "Bottle", "Frog", "Funk", "Glass", "Hero", "Morse", "Ping", "Pop", "Purr", "Sosumi", "Submarine", "Tink"] {
            let out = dir.join(format!("{name}.wav"));
            let ok = std::process::Command::new("/usr/bin/afconvert").args(["-f", "WAVE", "-d", "LEF32@16000", "-c", "1"]).arg(format!("/System/Library/Sounds/{name}.aiff")).arg(&out).status().is_ok_and(|s| s.success());
            if !ok { continue; }
            let bytes = std::fs::read(&out).unwrap();
            let at = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
            real.push((name, bytes[at..].chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect::<Vec<f32>>()));
        }
        let _ = std::fs::remove_dir_all(&dir);
        if real.is_empty() { eprintln!("no system sounds here, skipped"); return; }
        let mut known = vec![];
        for (name, x) in &real {
            let c = codes(&room(1, 0.002, 24_000, &[(4_000, x.iter().map(|v| v * 0.6).collect())]), 16_000);
            if let Some(first) = c.first() { known.push((name.to_string(), *first)); }
        }
        let sharp: Vec<&str> = known.iter().map(|k| k.0.as_str()).collect();
        eprintln!("sharp enough to be a sound: {sharp:?}");
        assert!(known.len() >= 3, "{sharp:?}");
        // Everything learned at once: a sound may go unnamed when two are near-twins, never misnamed.
        // One learned alone, as a snap usually is: it is known again in other rooms and loudnesses.
        let (mut alone, mut heard, mut wrong, mut unnamed) = (0, 0, vec![], 0);
        for (name, x) in real.iter().filter(|r| sharp.contains(&r.0)) {
            let own = vec![known.iter().find(|k| k.0 == *name).unwrap().clone()];
            for (seed, loud, noise) in [(21, 0.3, 0.004), (22, 0.9, 0.001), (23, 0.5, 0.008)] {
                let c = codes(&room(seed, noise, 24_000, &[(6_000, x.iter().map(|v| v * loud).collect())]), 16_000);
                let Some(c) = c.first() else { continue };
                heard += 1;
                match which(&known, c) { Some(n) if n != *name => wrong.push((name.to_string(), n.to_string())), None => unnamed += 1, _ => {} }
                alone += (which(&own, c) == Some(*name)) as usize;
            }
        }
        eprintln!("{heard} heard again; alone {alone} known; all learned: {unnamed} unnamed, wrong {wrong:?}");
        assert!(wrong.is_empty(), "taken for another sound: {wrong:?}");
        assert!(alone * 10 >= heard * 8, "{alone} of {heard} known again");
    }

}

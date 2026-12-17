use crate::Result;
use std::path::{Path, PathBuf};
#[path = "metal.rs"]
mod metal;
use std::sync::{Arc, Mutex};

pub struct Ear {
    worker: Arc<Mutex<metal::Worker>>,
    lane: u32,
    pending: Vec<f32>,
    rate: i32,
}

impl Ear {
    pub fn open(dir: &Path) -> Result<Self> {
        Ok(Self {
            worker: Arc::new(Mutex::new(metal::Worker::spawn("FlashASR", &[dir])?)),
            lane: 0,
            pending: Vec::new(),
            rate: 0,
        })
    }
    /// One set of weights, with independent audio and decoder state for the Mac's sound.
    pub(crate) fn system_audio(&self) -> Self {
        Self {
            worker: self.worker.clone(),
            lane: 1,
            pending: Vec::new(),
            rate: 0,
        }
    }
    #[cfg(test)]
    pub(crate) fn terminate_worker(&mut self) {
        self.worker.lock().unwrap().terminate();
    }
    pub fn reset(&mut self) -> Result<()> {
        self.pending.clear();
        self.rate = 0;
        self.worker.lock().unwrap().reset(self.lane)
    }
    pub fn push(&mut self, x: &[f32], rate: i32, end: bool) -> Result<Option<String>> {
        if !(8000..=96000).contains(&rate) {
            return Err("Invalid sample rate".into());
        }
        if !x.is_empty() && self.rate != 0 && self.rate != rate {
            self.reset()?;
            return Err("Sample rate changed during speech".into());
        }
        let rate = if x.is_empty() && self.rate != 0 {
            self.rate
        } else {
            rate
        };
        self.rate = if end { 0 } else { rate };
        // Match the partial transcript interval in native/moonshine.cpp.
        // A final block always goes through immediately, even for a short word.
        if !end && self.pending.len() + x.len() < rate as usize * 640 / 1000 {
            self.pending.extend_from_slice(x);
            return Ok(None);
        }
        let mut worker = self.worker.lock().unwrap();
        if self.pending.is_empty() {
            return worker.push(self.lane, x, rate, end);
        }
        self.pending.extend_from_slice(x);
        let result = worker.push(self.lane, &self.pending, rate, end);
        self.pending.clear();
        result
    }
}
/// Names the resident worker loads, in wire order. The first is the default.
pub const VOICES: [&str; 2] = ["zoey", "harper"];
pub fn voice_index(name: &str) -> Option<usize> {
    VOICES.iter().position(|v| *v == name)
}
/// One Phonon process holds the shared weights and both voices.
pub struct Voice {
    worker: Option<metal::Worker>,
    dir: PathBuf,
}
impl Voice {
    pub fn open(dir: &Path) -> Result<Self> {
        Ok(Self {
            worker: Some(metal::Worker::spawn("FlashVoice", &[dir])?),
            dir: dir.to_owned(),
        })
    }
    pub fn run(
        &mut self,
        text: &str,
        voice: usize,
        callback: &mut dyn FnMut(&[f32]) -> bool,
    ) -> Result<()> {
        if voice >= VOICES.len() {
            return Err("Unknown voice".into());
        }
        if text.trim().is_empty() {
            return Ok(());
        }
        if self.worker.is_none() {
            self.worker = Some(metal::Worker::spawn("FlashVoice", &[&self.dir])?);
        }
        let result = self.worker.as_mut().unwrap().speak(text, voice, callback);
        if result.is_err() {
            // Never replay a partially delivered phrase. Reconnect for the next phrase.
            self.worker.take();
        }
        result
    }
}

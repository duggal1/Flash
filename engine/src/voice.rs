use crate::Result;
use std::path::{Path, PathBuf};
#[path = "metal.rs"]
mod metal;
use std::sync::{Arc, Mutex};

/// One lane of the resident Nemotron worker. Every block goes to the model the moment it
/// arrives. The model buffers its own lookahead.
pub struct Ear {
    worker: Arc<Mutex<metal::Worker>>,
    lane: u32,
    rate: i32,
}

impl Ear {
    pub fn open(dir: &Path) -> Result<Self> {
        Ok(Self {
            worker: Arc::new(Mutex::new(metal::Worker::spawn("FlashASR", &[dir])?)),
            lane: 0,
            rate: 0,
        })
    }
    /// One set of weights, with independent audio and decoder state for the Mac's sound.
    pub(crate) fn system_audio(&self) -> Self {
        Self {
            worker: self.worker.clone(),
            lane: 1,
            rate: 0,
        }
    }
    /// Only switch streams before the first sample of a new utterance.
    pub(crate) fn confirmation(&mut self, pending: bool) {
        debug_assert_eq!(self.rate, 0);
        self.lane = if pending { 2 } else { 0 };
    }

    #[cfg(test)]
    pub(crate) fn terminate_worker(&mut self) {
        self.worker.lock().unwrap().terminate();
    }
    #[cfg(test)]
    pub(crate) fn freeze_worker(&mut self) {
        self.worker.lock().unwrap().freeze();
    }
    pub fn reset(&mut self) -> Result<()> {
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
        self.worker.lock().unwrap().push(self.lane, x, rate, end)
    }
}
/// Names the resident worker loads, in wire order. The first is the default.
pub const VOICES: [&str; 5] = ["zoey", "harper", "juniper", "everly", "bryony"];
pub fn voice_index(name: &str) -> Option<usize> {
    VOICES.iter().position(|v| *v == name)
}
/// One Phonon process holds the shared weights and all voices.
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
        if text.len() > 65536 || text.contains('\0') { return Err("Invalid speech input".into()); }
        let mut started = false;
        for attempt in 0..2 {
            if self.worker.is_none() {
                self.worker = Some(metal::Worker::spawn("FlashVoice", &[&self.dir])?);
            }
            let result = self.worker.as_mut().unwrap().speak(text, voice, &mut |data| {
                started |= !data.is_empty();
                callback(data)
            });
            if result.is_ok() { return result; }
            self.worker.take();
            if started || attempt == 1 { return result; }
        }
        unreachable!()
    }
}

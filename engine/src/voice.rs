use crate::Result;
use std::path::{Path, PathBuf};
#[path = "metal.rs"]
mod metal;
pub struct Ear(metal::Worker);
impl Ear {
    pub fn open(dir: &Path) -> Result<Self> {
        metal::Worker::spawn(
            "FlashASR",
            &[&dir.join("nemotron-3.5-asr-streaming-0.6b.q8_0.gguf")],
        )
        .map(Self)
    }
    pub(crate) fn fast(dir: &Path) -> Result<Self> {
        metal::Worker::spawn("FlashInput", &[dir]).map(Self)
    }
    #[cfg(test)]
    pub(crate) fn terminate_worker(&mut self) {
        self.0.terminate();
    }
    pub fn reset(&mut self) -> Result<()> {
        self.0.reset()
    }
    pub fn push(&mut self, x: &[f32], rate: i32, end: bool) -> Result<Option<String>> {
        self.0.push(x, rate, end)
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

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
pub struct Voice {
    worker: Option<metal::Worker>,
    dir: PathBuf,
    resources: PathBuf,
}
impl Voice {
    pub fn open(dir: &Path) -> Result<Self> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let resources = exe
            .parent()
            .ok_or("Missing executable directory")?
            .join("../Resources/speech");
        let resources = if resources.is_dir() {
            resources
        } else {
            std::path::PathBuf::from(
                std::env::var_os("FLASH_SDK").ok_or("Missing speech resources")?,
            )
            .join("speech")
        };
        let worker = metal::Worker::spawn("FlashVoice", &[dir, &resources])?;
        Ok(Self {
            worker: Some(worker),
            dir: dir.to_owned(),
            resources,
        })
    }
    pub fn run(
        &mut self,
        s: &str,
        male: bool,
        callback: &mut dyn FnMut(&[f32]) -> bool,
    ) -> Result<()> {
        if self.worker.is_none() {
            self.worker = Some(metal::Worker::spawn(
                "FlashVoice",
                &[&self.dir, &self.resources],
            )?);
        }
        let result = self.worker.as_mut().unwrap().speak(s, male, callback);
        if result.is_err() {
            // Never replay a partially delivered phrase. Reconnect for the next phrase.
            self.worker.take();
        }
        result
    }
}

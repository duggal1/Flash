//! Optional synthetic input at microphone pace. All PCM stays inside the isolated test.
use super::{Host, Runtime, TestHost};
use flash_engine::{voice::Voice, Result};
use serde_json::json;
use std::{
    path::Path,
    sync::{mpsc::Receiver, Arc},
    thread,
    time::{Duration, Instant},
};

pub struct Source {
    model: Voice,
    voice: usize,
}

impl Source {
    pub fn new(
        app: &Arc<Runtime>,
        root: &Path,
        ready: Receiver<Result<()>>,
    ) -> Result<Option<Self>> {
        let Some(choice) = std::env::var("FLASH_REVIEW_SPEECH").ok() else {
            return Ok(None);
        };
        let voice = match choice.as_str() {
            "zoey" => 0,
            "harper" => 1,
            _ => return Err("Expected a test speaker name.".into()),
        };
        for role in ["listen", "speak"] {
            if !root.join(role).is_dir() {
                return Err("Clone the two models into an isolated test home.".into());
            }
            app.start_voice(role.into());
        }
        for _ in 0..2 {
            ready
                .recv_timeout(Duration::from_secs(60))
                .map_err(|_| "Speech failed to start.")??;
        }
        app.microphone(true)?;
        let model = Voice::open(&root.join("speak/phonon-31m"))?;
        Ok(Some(Self { model, voice }))
    }

    pub fn speak(&mut self, app: &Arc<Runtime>, host: &TestHost, request: &str) -> Result<()> {
        const RATE: usize = 24000;
        let mut prompt = vec![0.0; RATE / 4];
        self.model.run(request, self.voice, &mut |buffer| {
            prompt.extend_from_slice(buffer);
            true
        })?;
        let last = prompt
            .iter()
            .rposition(|x| x.abs() > 0.002)
            .ok_or("Silent speech fixture")?
            + 1;
        prompt.resize(last + RATE, 0.0);
        let began = Instant::now();
        let offset = began.duration_since(host.start);
        host.emit(json!({"kind":"input","value":{"voice":self.voice,"end":(offset+Duration::from_secs_f64(last as f64 / RATE as f64)).as_millis()}}));
        for (index, block) in prompt.chunks(480).enumerate() {
            let due = began + Duration::from_millis((index as u64 + 1) * 20);
            thread::sleep(due.saturating_duration_since(Instant::now()));
            app.audio(block, RATE as i32);
        }
        Ok(())
    }
}

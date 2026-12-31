use super::*;

const NAME: &str = "Nemotron 3.5 ASR Streaming 0.6B";

pub(super) struct Recognition {
    ear: Option<Ear>,
    folder: PathBuf,
    pub(super) failed: bool,
}

impl Recognition {
    pub(super) fn load(app: &Runtime) -> Result<Self> {
        // Warm the model while the desktop starts. Capture still waits for permission.
        std::thread::scope(|scope| {
            let model = scope.spawn(|| Self::prepare(app));
            app.emit(0, "capture", "preparing");
            app.resume_after_grant();
            model.join().map_err(|_| "Speech recognition failed to start")?
        })
    }

    fn prepare(app: &Runtime) -> Result<Self> {
        let folder = assets::install(&app.root, "listen", |done, total, downloading| {
            app.emit(
                0,
                "listen",
                json!({"done":done,"total":total,"downloading":downloading}),
            );
        })?;
        app.emit(0, "listen", json!({"loading":true}));
        let recognizer = Self::open(app, folder)?;
        app.emit(0, "prepared", NAME);
        app.emit(0, "recognizer", NAME);
        Ok(recognizer)
    }

    fn open(app: &Runtime, folder: PathBuf) -> Result<Self> {
        let mut ear = Ear::open(&folder)?;
        ear.push(&[0.; 5120], 16000, true)?;
        *app.room.decoder.lock().unwrap() = Some(ear.system_audio());
        Ok(Self {
            ear: Some(ear),
            folder,
            failed: false,
        })
    }

    fn reopen(&mut self, app: &Runtime) {
        match Self::open(app, self.folder.clone()) {
            Ok(ready) => {
                self.ear = ready.ear;
                app.emit(0, "recognizer", NAME);
            }
            Err(error) => app.emit(0, "missed", format!("Recognition unavailable. Retrying on next speech. {error}")),
        }
    }

    fn recover(&mut self, app: &Runtime, error: String) {
        self.failed = true;
        app.room.decoder.lock().unwrap().take();
        self.ear.take();
        app.emit(0, "partial", "");
        app.emit(0, "missed", format!("Restarting recognition. Please repeat. {error}"));
        self.reopen(app);
    }

    pub(super) fn boundary(&mut self, app: &Runtime, pending: bool) {
        if self.ear.is_none() {
            self.reopen(app);
        }
        if let Some(ear) = &mut self.ear {
            ear.confirmation(pending);
            self.failed = false;
        }
    }

    pub(super) fn reset(&mut self, app: &Runtime) -> Result<()> {
        if let Some(ear) = &mut self.ear {
            if let Err(e) = ear.reset() {
                self.recover(app, e);
            }
        }
        Ok(())
    }

    pub(super) fn push(
        &mut self,
        app: &Runtime,
        x: &[f32],
        rate: i32,
        end: bool,
    ) -> Result<Option<String>> {
        if self.failed {
            return Ok(None);
        }
        let Some(ear) = &mut self.ear else { return Ok(None) };
        match ear.push(x, rate, end) {
            Ok(text) => Ok(text),
            Err(e) => {
                self.recover(app, e);
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Sealed;
    impl Host for Sealed {
        fn emit(&self, _: Value) {}
        fn native(&self, cmd: Value) -> Result<Value> {
            panic!("Unexpected desktop call {cmd}")
        }
        fn pcm(&self, _: &[f32]) -> f64 {
            -1.
        }
    }

    #[test]
    #[ignore = "requires Nemotron and stop PCM"]
    fn mic_and_system_audio_stream_independently() {
        let dir = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap()).join("listen");
        let mut mic = Ear::open(&dir).unwrap();
        let mut room = mic.system_audio();
        let bytes = std::fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
        let samples = std::iter::repeat_n(0., 5120)
            .chain(
                bytes
                    .chunks_exact(4)
                    .map(|c| f32::from_le_bytes(c.try_into().unwrap())),
            )
            .chain(std::iter::repeat_n(0., 4800))
            .collect::<Vec<_>>();
        {
            let mut partial = false;
            for block in samples.chunks(512) {
                partial |= mic.push(block, 16000, false).unwrap().is_some();
                assert!(room.push(&[0.; 512], 16000, false).unwrap().is_none());
            }
            assert!(partial);
            assert!(room.push(&[], 16000, true).unwrap().is_none());
            assert!(mic
                .push(&[], 16000, true)
                .unwrap()
                .unwrap()
                .eq_ignore_ascii_case("stop"));
        }
        let upsampled = samples.iter().flat_map(|s| [*s; 3]).collect::<Vec<_>>();
        for block in upsampled.chunks(512) {
            room.push(block, 48000, false).unwrap();
        }
        assert!(room
            .push(&[], 48000, true)
            .unwrap()
            .unwrap()
            .eq_ignore_ascii_case("stop"));
        mic.push(&samples, 16000, false).unwrap();
        mic.reset().unwrap();
        assert!(mic.push(&[], 16000, true).unwrap().is_none());
    }

    #[test]
    #[ignore = "requires local pinned models and stop PCM"]
    fn worker_death_discards_interrupted_speech_and_reopens_at_boundary() {
        recovery(false);
    }

    #[test]
    #[ignore = "real Nemotron, suspended process, failed reload, new speech"]
    fn frozen_worker_after_twenty_seconds_recovers_even_after_failed_reload() {
        recovery(true);
    }

    fn recovery(freeze: bool) {
        let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
        let dir = root.join("listen");
        let app = Runtime::new(Arc::new(Sealed), root);
        let mut ears = Recognition::open(&app, dir).unwrap();
        ears.push(&app, &[0.; 5120], 16000, false).unwrap();
        let model = ears.folder.clone();
        if freeze {
            for _ in 0..200 {
                ears.push(&app, &[0.; 1600], 16000, false).unwrap();
                std::thread::sleep(Duration::from_millis(100));
            }
            ears.ear.as_mut().unwrap().freeze_worker();
            ears.folder = model.join("missing-during-reload");
        } else {
            ears.ear.as_mut().unwrap().terminate_worker();
        }
        let began = Instant::now();
        assert_eq!(ears.push(&app, &[0.; 5120], 16000, false).unwrap(), None);
        assert!(ears.failed);
        if freeze {
            eprintln!("Frozen worker detected and reload failed after {:?}", began.elapsed());
            assert!(began.elapsed() < Duration::from_secs(10));
            assert!(ears.ear.is_none());
            ears.folder = model;
        }
        let bytes = std::fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
        let samples: Vec<_> = std::iter::repeat_n(0., 5120)
            .chain(
                bytes
                    .chunks_exact(4)
                    .map(|c| f32::from_le_bytes(c.try_into().unwrap())),
            )
            .chain(std::iter::repeat_n(0., 4800))
            .collect();
        for (round, expected) in [None, Some("stop")].into_iter().enumerate() {
            if round == 1 {
                ears.boundary(&app, true);
            }
            for chunk in samples.chunks(320) {
                let text = ears.push(&app, chunk, 16000, false).unwrap();
                if round == 0 {
                    assert_eq!(text, None);
                }
            }
            let text = ears.push(&app, &[], 16000, true).unwrap();
            assert_eq!(text.map(|s| s.to_lowercase()).as_deref(), expected);
            if freeze && round == 1 {
                eprintln!("Next stop recognized after {:?} including failure", began.elapsed());
            }
        }
    }
}

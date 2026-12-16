// Single consumer. Loader events can never overwrite an in-flight utterance.
use super::*;

enum Loaded {
    Progress(Value),
    Primary(Result<Ear>),
    Bootstrap(Result<Ear>),
}

pub(super) struct Recognition {
    rx: mpsc::Receiver<Loaded>,
    primary: Option<Ear>,
    bootstrap: Option<Ear>,
    failed: bool,
}

impl Recognition {
    pub(super) fn load(app: &Runtime) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let root = app.root.clone();
        let tx2 = tx.clone();
        let events = app.host.clone();
        thread::spawn(move || {
            let result = (|| {
                let folder = assets::install(&root, "listen", |_, _, _| {})?;
                let mut ear = Ear::open(&folder)?;
                ear.push(&[0.; 5120], 16000, true)?;
                Ok(ear)
            })();
            if result.is_ok() {
                events.emit(json!({"kind":"prepared","id":0,"value":"Nemotron"}));
            }
            let _ = tx2.send(Loaded::Primary(result));
        });
        let root = app.root.clone();
        let events = app.host.clone();
        thread::spawn(move || {
            let result = (|| {
                let folder = assets::bootstrap(&root, |done, total, downloading| {
                    let _ = tx.send(Loaded::Progress(
                        json!({"done":done,"total":total,"downloading":downloading}),
                    ));
                })?;
                let _ = tx.send(Loaded::Progress(json!({"loading":true})));
                let mut ear = Ear::fast(&folder)?;
                ear.push(&[0.; 5120], 16000, true)?;
                Ok(ear)
            })();
            if result.is_ok() {
                events.emit(json!({"kind":"prepared","id":0,"value":"FastConformer"}));
            }
            let _ = tx.send(Loaded::Bootstrap(result));
        });
        // The desktop host waits here for the saved autostart preference.
        // Both loaders run while the device negotiates its hardware format.
        app.emit(0, "capture", "preparing");
        app.resume_after_grant();
        let mut engines = Self {
            rx,
            primary: None,
            bootstrap: None,
            failed: false,
        };
        let mut failures = Vec::new();
        while engines.primary.is_none() && engines.bootstrap.is_none() {
            let Ok(event) = engines.rx.recv() else {
                return Err(format!(
                    "Speech decoders unavailable. {}",
                    failures.join(" ")
                ));
            };
            if let Loaded::Progress(value) = event {
                app.emit(0, "listen", value);
                continue;
            }
            if let Err(e) = engines.install(event, app) {
                failures.push(e);
            }
        }
        for failure in failures {
            app.notice(&failure);
        }
        Ok(engines)
    }
    fn install(&mut self, event: Loaded, app: &Runtime) -> Result<()> {
        match event {
            Loaded::Primary(result) => {
                self.primary = Some(result?);
                app.emit(0, "recognizer", "Nemotron");
            }
            Loaded::Bootstrap(result) => {
                self.bootstrap = Some(result?);
                if self.primary.is_none() {
                    app.emit(0, "recognizer", "FastConformer");
                }
            }
            Loaded::Progress(_) => {}
        }
        Ok(())
    }
    pub(super) fn boundary(&mut self, app: &Runtime) {
        while let Ok(event) = self.rx.try_recv() {
            if let Err(e) = self.install(event, app) {
                app.notice(&e);
            }
        }
        self.failed = false;
    }
    fn current(&mut self) -> Result<&mut Ear> {
        self.primary
            .as_mut()
            .or(self.bootstrap.as_mut())
            .ok_or_else(|| "No working speech decoder".into())
    }
    fn recover(&mut self, app: &Runtime, error: String) -> Result<()> {
        if self.primary.take().is_none() {
            return Err(error);
        }
        self.boundary(app);
        if self.bootstrap.is_none() {
            return Err(error);
        }
        // Dropping a prefix could invert intent. Never execute the suffix.
        self.failed = true;
        app.emit(0, "partial", "");
        app.emit(0, "recognizer", "FastConformer");
        app.notice(&format!(
            "Nemotron interrupted. Using FastConformer. Please repeat. {error}"
        ));
        Ok(())
    }
    pub(super) fn reset(&mut self, app: &Runtime) -> Result<()> {
        if let Err(e) = self.current()?.reset() {
            self.recover(app, e)?;
        }
        Ok(())
    }
    pub(super) fn finish_in_noise(
        &mut self,
        app: &Runtime,
        x: &[f32],
        rate: i32,
    ) -> Result<Option<String>> {
        if self.primary.is_none() {
            return self.push(app, x, rate, true);
        }
        // A broadband tail isn't clean right context for a streaming encoder.
        // Supply one silent 160 ms encoder step immediately, without waiting
        // for another callback. Only the final hypothesis can reach dispatch.
        self.push(app, x, rate, false)?;
        static SILENCE: [f32; 15360] = [0.; 15360];
        self.push(app, &SILENCE[..rate as usize * 160 / 1000], rate, true)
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
        match self.current()?.push(x, rate, end) {
            Ok(text) => Ok(text),
            Err(e) => {
                self.recover(app, e)?;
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
        fn pcm(&self, _: &[f32]) -> bool {
            false
        }
    }

    #[test]
    #[ignore = "requires local pinned models and stop PCM"]
    fn worker_death_discards_interrupted_speech_and_reopens_at_boundary() {
        let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
        let dir = root.join("listen");
        let app = Runtime::new(Arc::new(Sealed), root);
        let (tx, rx) = mpsc::channel();
        let mut ears = Recognition {
            rx,
            primary: None,
            bootstrap: Some(Ear::fast(&dir).unwrap()),
            failed: false,
        };
        tx.send(Loaded::Primary(Ear::open(&dir))).unwrap();
        ears.push(&app, &[0.; 320], 16000, false).unwrap();
        assert!(ears.primary.is_none());
        ears.reset(&app).unwrap();
        ears.boundary(&app);
        ears.push(&app, &[0.; 5120], 16000, false).unwrap();
        ears.primary.as_mut().unwrap().terminate_worker();
        assert_eq!(ears.push(&app, &[0.; 320], 16000, false).unwrap(), None);
        assert!(ears.failed && ears.primary.is_none());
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
                ears.boundary(&app);
            }
            for chunk in samples.chunks(320) {
                let text = ears.push(&app, chunk, 16000, false).unwrap();
                if round == 0 {
                    assert_eq!(text, None);
                }
            }
            let text = ears.push(&app, &[], 16000, true).unwrap();
            assert_eq!(text.as_deref(), expected);
        }
    }
}

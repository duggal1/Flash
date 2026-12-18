//! The two resident voice threads. The microphone never waits for the network or the screen.
use super::*;

/// Speakers and room keep Flash's last words audible for a moment after they finish.
const OWN_VOICE: Duration = Duration::from_millis(350);
/// Answers buffer 250 ms at 24 kHz. Short task announcements start at 100 ms.
const CUSHION_SAMPLES: usize = 6_000;

/// While Flash talks, the microphone hears both voices. A closing "stop" quiets the speech only.
fn heard_stop(text: &str) -> bool {
    text.split_whitespace()
        .last()
        .is_some_and(|w| w.trim_matches(|c: char| !c.is_alphabetic()).eq_ignore_ascii_case("stop"))
}
/// True when most of the words cannot be Flash's own, so somebody is talking over it.
fn someone_else(heard: &str, uttered: &str) -> bool {
    let words = |t: &str| -> Vec<String> {
        t.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let own: HashSet<String> = words(uttered).into_iter().collect();
    let all = words(heard);
    let new = all.iter().filter(|w| !own.contains(*w)).count();
    new >= 3 && new * 10 >= all.len() * 7
}

// With hardware processing, require an exact contiguous phrase. Shared words
// alone must not block a short correction or an unrelated command.
fn repeats_phrase(heard: &str, spoken: &str) -> bool {
    let tokens = |text: &str| text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty()).map(str::to_lowercase).collect::<Vec<_>>();
    let phrase = tokens(heard);
    !phrase.is_empty() && tokens(spoken).windows(phrase.len()).any(|w| w == phrase)
}

impl Runtime {
    /// Says `text` after whatever is already queued.
    pub fn speak(&self, task: u64, text: &str) {
        self.enqueue(task, text, false)
    }
    pub(super) fn enqueue(&self, task: u64, text: &str, progress: bool) {
        let words = speech::spoken(text);
        if words.is_empty() || !self.spoken.load(Ordering::Acquire) {
            return;
        }
        let epoch = self.epoch.load(Ordering::Acquire);
        if let Some(tx) = self.speaker.lock().unwrap().as_ref() {
            let cancelled = self.jobs.lock().unwrap().get(&task).cloned();
            if tx.try_send(Phrase { cancelled, queued: Instant::now(), progress, task, epoch, words, preview: None }).is_err() {
                self.emit(task, "audio", "Voice output could not be queued.");
            }
        }
    }
    /// Stream a short sample, even with spoken replies off. Nothing is saved.
    pub fn preview(&self, name: &str) -> Result<()> {
        let voice = voice_index(name).ok_or("Unknown voice")?;
        let speaker = self.speaker.lock().unwrap().clone();
        let speaker = speaker.ok_or("The voice is still getting ready.")?;
        self.hush();
        speaker
            .try_send(Phrase {
                cancelled: None, queued: Instant::now(), progress: false,
                task: 0,
                epoch: self.epoch.load(Ordering::Acquire),
                words: format!(
                    "Hi, I'm {}. Tell me what you need, and I'll get it done.",
                    if voice == 0 { "Zoey" } else { "Harper" }
                ),
                preview: Some(voice),
            })
            .map_err(|_| "The voice is busy. Try again.".into())
    }

    // Playback ends on silence, even if synthesis is still computing its next batch.
    pub(super) fn end_preview(&self) {
        if self.previewing.swap(false, Ordering::AcqRel) {
            self.emit(0, "preview", "");
        }
    }

    /// True while queued speech is still playing, or ended less than `after` ago.
    pub(super) fn speaking(&self, after: Duration) -> bool {
        self.playback.lock().unwrap().is_some_and(|end| Instant::now() < end + after)
    }
    fn play(&self, task: u64, data: &[f32]) -> bool {
        if data.is_empty() {
            return true;
        }
        let left = self.host.pcm(data);
        if left < 0. {
            self.emit(task, "audio", "The speaker stopped working.");
            return false;
        }
        *self.playback.lock().unwrap() = Some(Instant::now() + Duration::from_secs_f64(left));
        true
    }

    pub(super) fn talk(&self, rx: Receiver<Phrase>) -> Result<()> {
        let folder = assets::install(&self.root, "speak", |done, total, downloading| {
            self.emit(0, "speak", json!({"done":done,"total":total,"downloading":downloading}))
        })?;
        self.emit(0, "speak", json!({"loading":true}));
        let mut voice = Voice::open(&folder)?;
        // Only short, fully synthesized announcements are reused. Never cache answers,
        // previews, a cancelled stream, or another voice's rendition under the same key.
        let mut announcements: VecDeque<(usize, String, Vec<f32>)> = VecDeque::new();
        self.emit(0, "speak", json!({"ready":true}));
        for phrase in rx {
            if phrase.progress && phrase.queued.elapsed() > Duration::from_millis(1200) { continue; }
            let valid = || self.epoch.load(Ordering::Acquire) == phrase.epoch
                && !phrase.cancelled.as_ref().is_some_and(|stop| stop.load(Ordering::Acquire));
            if !valid() {
                continue;
            }
            if let Some(n) = phrase.preview {
                self.emit(0, "preview", VOICES[n]);
                self.previewing.store(true, Ordering::Release);
                if !valid() {
                    self.end_preview();
                    continue;
                }
            }
            let speaker = phrase.preview.unwrap_or_else(|| self.voice.load(Ordering::Acquire));
            // If the first 250 ms takes over half its playback time to generate,
            // collect 750 ms before starting so a slow batch cannot drain the queue.
            let started = Instant::now();
            let mut held = Vec::with_capacity(CUSHION_SAMPLES);
            // Remember only phrases that actually reach playback, including previews.
            let mut first = true;
            let mut reported = false;
            let mut failed = false;
            let mut play = |pcm: &[f32]| {
                if first {
                    let continuous = self.speaking(OWN_VOICE);
                    let mut recent = self.uttered.lock().unwrap();
                    if !continuous { recent.clear(); }
                    recent.push(' ');
                    recent.push_str(&phrase.words);
                    let extra = recent.len().saturating_sub(1200);
                    if let Some((cut, _)) = recent.char_indices().find(|(i, _)| *i >= extra) {
                        recent.drain(..cut);
                    }
                    first = false;
                }
                if !valid() { return false; }
                let accepted = self.play(phrase.task, pcm);
                failed |= !accepted;
                if accepted && !reported && pcm.iter().any(|s| s.abs() > 0.0001) {
                    reported = true;
                    self.emit(phrase.task, "timing", json!({"first_pcm_ms":phrase.queued.elapsed().as_millis()}));
                }
                // A stop can land inside the host call while the device opens.
                // This is the sole producer, so the next phrase cannot be playing yet.
                if !valid() {
                    let _ = self.host.native(json!({"cmd":"silence"}));
                    *self.playback.lock().unwrap() = None;
                    return false;
                }
                accepted
            };
            let cushion = if phrase.progress { 2400 } else { CUSHION_SAMPLES };
            if phrase.progress {
                if let Some((_, _, samples)) = announcements.iter().find(|(v, words, _)| *v == speaker && *words == phrase.words) {
                    for block in samples.chunks(4800) {
                        if !play(block) { break; }
                    }
                    self.emit(phrase.task, "timing", json!({"synthesis_ms":0, "cached":true}));
                    continue;
                }
            }
            let mut cached = phrase.progress.then(Vec::new);
            let mut flowing = false;
            let result = voice.run(&phrase.words, speaker, &mut |data| {
                if let Some(samples) = cached.as_mut() {
                    if samples.len() + data.len() <= 72_000 {
                        samples.extend_from_slice(data);
                    } else {
                        cached = None;
                    }
                }
                if !valid() {
                    return false;
                }
                if !flowing {
                    held.extend_from_slice(data);
                    if held.len() < cushion
                        || (held.len() < 3 * cushion
                            && started.elapsed() > Duration::from_micros(cushion as u64 * 1000000 / 48000))
                    {
                        return true;
                    }
                    flowing = true;
                    return play(&std::mem::take(&mut held));
                }
                data.is_empty() || play(data)
            });
            if result.is_ok() && !held.is_empty() && valid() {
                play(&held);
            }
            if result.is_ok() && !failed && reported && valid() {
                if let Some(samples) = cached {
                    if announcements.len() == 16 { announcements.pop_front(); }
                    announcements.push_back((speaker, phrase.words.clone(), samples));
                }
            }
            if let Err(e) = result {
                self.emit(phrase.task, "audio", e)
            }
            if valid() && reported {
                self.emit(phrase.task, "timing", json!({"synthesis_ms":started.elapsed().as_millis()}));
            }
            if phrase.preview.is_some() {
                self.end_preview();
            }
        }
        Ok(())
    }

    pub(super) fn listen(self: &Arc<Self>) -> Result<()> {
        // A deep queue absorbs model warmup. Audio is late rather than lost: nothing here
        // ever drops what the person said without showing it.
        let (tx, rx) = mpsc::sync_channel::<Frame>(4096);
        *self.listener.lock().unwrap() = Some(tx);
        let mut ear = recognition::Recognition::load(self)?;
        self.emit(0, "listen", json!({"ready":true}));
        let mut utterance = Utterance::default();
        let mut detector = Detector::default();
        let mut ring = VecDeque::<f32>::new();
        let mut last = 0;
        let mut old_rate = 0;
        let mut meter = Instant::now();
        while let Ok(frame) = rx.recv() {
            // Muting or pausing changes the generation. That is their choice, not a loss.
            if frame.generation != self.mic_gen.load(Ordering::Acquire) {
                if utterance.active {
                    ear.reset(self)?;
                    self.emit(0, "partial", "");
                    utterance = Utterance::default();
                }
                ring.clear();
                continue;
            }
            if last != frame.generation || old_rate != frame.rate {
                // Never dispatch a fragment after a mute, even if no stale frame was queued.
                if utterance.active && old_rate != 0 {
                    ear.reset(self)?;
                    self.emit(0, "partial", "");
                    if last == frame.generation {
                        self.emit(0, "missed", "The microphone changed during speech. Please repeat.");
                    }
                }
                last = frame.generation;
                old_rate = frame.rate;
                utterance = Utterance::default();
                ring.clear();
                detector = Detector::default();
            }
            if frame.gap {
                ring.clear();
                utterance.damaged = true;
                self.emit(0, "missed", "Microphone audio was interrupted.");
            }
            // Voice processing reduces leakage but cannot guarantee isolation.
            let cancelled = self.cancelling.load(Ordering::Acquire);
            let speaking = self.speaking(OWN_VOICE);
            let data = &frame.data[..frame.len];
            let rate = frame.rate;
            let (edge, level) =
                detector.feed(data, rate as u32, self.sensitivity.load(Ordering::Acquire) as f32 / 100.);
            if meter.elapsed().as_millis() > 65 {
                self.emit(0, "level", level);
                meter = Instant::now()
            }
            if !utterance.active {
                ring.extend(data);
                let excess = ring.len().saturating_sub(rate as usize * 360 / 1000);
                ring.drain(..excess);
                if edge != Edge::Start {
                    continue;
                }
                ear.boundary(self.question.lock().unwrap().is_some());
                // Include the entire pre-roll. A late decoder must never let old words
                // answer a newer question.
                let started = frame
                    .at
                    .checked_sub(Duration::from_secs_f64(ring.len() as f64 / rate as f64))
                    .unwrap_or(frame.at);
                utterance = Utterance { active: true, started, stops: frame.stops, echo: speaking && !cancelled, processed: speaking && cancelled, ..Utterance::default() };
            }
            let input = if edge == Edge::Start {
                // Supply the streaming encoder with left context even on the first callback.
                let minimum = rate as usize * 360 / 1000;
                if ring.len() < minimum {
                    let missing = minimum - ring.len();
                    ring.resize(minimum, 0.);
                    ring.rotate_right(missing);
                }
                ring.make_contiguous() as &[f32]
            } else {
                data
            };
            let end = edge == Edge::End;
            let flush = Instant::now();
            let text = ear.push(self, input, rate, end)?;
            ring.clear();
            if self.mic_gen.load(Ordering::Acquire) != last {
                continue;
            }
            if !end {
                if let Some(t) = text {
                    self.partial(&t, &mut utterance, speaking);
                }
                continue;
            }
            self.emit(0, "timing", json!({"asr_flush_ms":flush.elapsed().as_millis(),
                "endpoint_queue_ms":flush.saturating_duration_since(frame.at).as_millis()}));
            self.finish(text, &mut utterance);
            utterance = Utterance::default();
        }
        Ok(())
    }

    /// Words still arriving. A stop acts now, never after the sentence ends.
    fn partial(self: &Arc<Self>, t: &str, utterance: &mut Utterance, speaking: bool) {
        utterance.heard |= !t.trim().is_empty();
        if utterance.echo && someone_else(t, &self.uttered.lock().unwrap()) {
            utterance.echo = false;
        }
        if utterance.stops != self.stops.load(Ordering::Acquire) { return; }
        let busy = speaking || !self.jobs.lock().unwrap().is_empty();
        // Said over Flash's own voice, the word arrives at the end of what Flash was saying.
        let over = utterance.echo && heard_stop(t) && !repeats_phrase(t, &self.uttered.lock().unwrap());
        if !utterance.acted && self.hearing() && busy && control::stop(t) {
            utterance.acted = true;
            self.stop(None);
            self.emit(0, "notice", "Stopped");
            // If the sentence goes on, as in "stop the music", the rest is a new request.
            utterance.stops = self.stops.load(Ordering::Acquire);
        }
        if over && !utterance.barged && !utterance.acted {
            self.hush();
            utterance.barged = true;
        }
        if utterance.echo || (utterance.processed && repeats_phrase(t, &self.uttered.lock().unwrap())) {
            return;
        }
        // They are talking over Flash: let them. Two words rule out a cough or a breath.
        if speaking && !utterance.barged && t.split_whitespace().count() >= 2 {
            utterance.barged = true;
            self.hush();
        }
        // Planner sessions open while the rest of the sentence arrives. Nothing acts on a partial.
        if utterance.prepared == 0 && utterance.heard && !utterance.acted && self.hearing() {
            // The live screen stream starts now too, so its first frame is here before the sentence ends.
            let host = self.host.clone();
            let app = Arc::downgrade(self);
            let generation = utterance.stops;
            std::thread::spawn(move || {
                if let Some(app) = app.upgrade().filter(|a| a.hearing() && a.stops.load(Ordering::Acquire) == generation) {
                    let working = !app.live.lock().unwrap().is_empty();
                    let _ = host.native(json!({"cmd":"observe","busy":working}));
                }
            });
            utterance.prepared = if busy { self.workers } else { 2 };
            self.prepare(utterance.prepared);
        }
        // A long sentence may hold several tasks. Only its length counts here, never its words.
        let room = (2 + t.split_whitespace().count() / 6).min(self.workers);
        if utterance.prepared > 0 && room > utterance.prepared {
            utterance.prepared = room;
            self.prepare(room);
        }
        self.emit(0, "partial", t);
    }

    /// The sentence ended. It runs, or the card says why it did not. Never silence.
    fn finish(self: &Arc<Self>, text: Option<String>, utterance: &mut Utterance) {
        let Some(t) = text.filter(|t| !t.trim().is_empty()) else {
            if utterance.heard {
                self.emit(0, "missed", "Speech ended without a transcript.");
            }
            self.emit(0, "partial", "");
            return;
        };
        // The Mac's own sound, when they let Flash hear it, is not the person talking.
        if self.playing(utterance.started) && room::replayed(&t, &self.played(utterance.started, true)) {
            self.emit(0, "partial", "");
            self.emit(0, "ignored", json!({"text": t, "why": "the Mac played it"}));
            return;
        }
        if utterance.echo && someone_else(&t, &self.uttered.lock().unwrap()) {
            utterance.echo = false;
        }
        let stop = control::stop(&t);
        let leak = utterance.processed && repeats_phrase(&t, &self.uttered.lock().unwrap());
        if (utterance.echo || leak) && !stop {
            self.emit(0, "partial", "");
            self.emit(0, "ignored", json!({"text": t, "why": "Flash's own voice"}));
            return;
        }
        self.emit(0, "transcript", &t);
        if utterance.damaged && !stop {
            self.emit(0, "missed", "Incomplete command. Please repeat.");
            return;
        }
        if !self.hearing() {
            return;
        }
        // A stop that already acted on a partial does not act twice.
        if utterance.acted && stop {
            return;
        }
        if let Err(e) = self.heard(&t, utterance.started, utterance.stops) {
            self.emit(0, "missed", e)
        }
    }
}

/// One sentence being heard.
struct Utterance {
    active: bool,
    started: Instant,
    stops: u64,
    /// Began while Flash talked, without the echo canceller.
    echo: bool,
    /// Overlapped playback with voice processing enabled.
    processed: bool,
    /// A partial "stop" already acted.
    acted: bool,
    /// They talked over Flash, which went quiet.
    barged: bool,
    heard: bool,
    damaged: bool,
    /// How many tasks there are sessions for.
    prepared: usize,
}
impl Default for Utterance {
    fn default() -> Self {
        Self { active: false, started: Instant::now(), stops: 0, echo: false, processed: false, acted: false, barged: false, heard: false, damaged: false, prepared: 0 }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires pinned Phonon and Nemotron models"]
    fn residual_playback_is_not_a_command() {
        struct Loopback(mpsc::Sender<Value>, Mutex<Vec<f32>>);
        impl Host for Loopback {
            fn emit(&self, event: Value) { let _ = self.0.send(event); }
            fn native(&self, command: Value) -> Result<Value> {
                self.emit(command);
                Ok(json!({"echo": true}))
            }
            fn pcm(&self, pcm: &[f32]) -> f64 {
                let mut output = self.1.lock().unwrap();
                output.extend_from_slice(pcm);
                output.len() as f64 / 24000.
            }
        }
        let (tx, rx) = mpsc::channel();
        let host = Arc::new(Loopback(tx, Mutex::default()));
        let app = Runtime::new(host.clone(), std::env::var_os("FLASH_MODELS").unwrap().into());
        let next = || rx.recv_timeout(Duration::from_secs(20)).unwrap();
        for role in ["listen", "speak"] {
            app.start_voice(role.into());
            while next()["value"]["ready"] != true {}
        }
        app.dictate(true);
        app.preview("harper").unwrap();
        loop {
            let event = next();
            if event["kind"] == "preview" && event["value"] == "" { break }
        }
        let output = std::mem::take(&mut *host.1.lock().unwrap());
        assert!(!output.is_empty());
        // Inject an attenuated copy after the simulated echo canceller.
        let leak: Vec<_> = std::iter::repeat_n(0., 12000)
            .chain(output.into_iter().map(|v| v * 0.1))
            .chain(std::iter::repeat_n(0., 24000)).collect();
        for block in leak.chunks(512) { app.audio(block, 24000); }
        // A subsequent independent command is the fence for all queued frames.
        let stop = std::fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
        let samples: Vec<_> = stop.chunks_exact(4)
            .map(|v| f32::from_le_bytes(v.try_into().unwrap())).collect();
        app.audio(&[0.; 8000], 16000);
        app.audio(&samples, 16000);
        app.audio(&[0.; 16000], 16000);
        let mut suppressed = 0;
        loop {
            let event = next();
            assert_ne!(event["cmd"], "act", "{event}");
            assert_ne!(event["kind"], "missed", "{event}");
            if event["kind"] == "ignored" {
                eprintln!("{event}");
                suppressed += 1;
            }
            if event["kind"] == "transcript" {
                assert!(control::stop(event["value"].as_str().unwrap()));
                assert!(suppressed > 0);
                break;
            }
        }
    }

    #[test]
    #[cfg(feature = "native")]
    #[ignore = "requires FLASH_MODELS and .sdk/test-speech"]
    fn commands_through_listener() {
        struct Desk(mpsc::Sender<Value>);
        impl Host for Desk {
            fn emit(&self, event: Value) { let _ = self.0.send(event); }
            fn native(&self, command: Value) -> Result<Value> {
                self.emit(command);
                Ok(json!(true))
            }
            fn pcm(&self, _: &[f32]) -> f64 { unreachable!() }
        }
        let (tx, rx) = mpsc::channel();
        let app = Runtime::new(Arc::new(Desk(tx)), std::env::var_os("FLASH_MODELS").unwrap().into());
        app.start_voice("listen".into());
        let next = || rx.recv_timeout(Duration::from_secs(20)).unwrap();
        while next()["value"]["ready"] != true {}
        app.microphone(true).unwrap();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.sdk/test-speech");
        let norm = |s: &str| s.to_lowercase().split_whitespace()
            .map(|s| s.trim_matches(|c: char| !c.is_alphanumeric())).collect::<Vec<_>>().join(" ");
        let mut misses = vec![];
        for row in std::fs::read_to_string(dir.join("ref.txt")).unwrap().lines() {
            let (key, expected) = row.split_once('|').unwrap();
            let wav = std::fs::read(dir.join(format!("{key}.wav"))).unwrap();
            let start = wav.windows(4).position(|p| p == b"data").unwrap();
            let len = u32::from_le_bytes(wav[start+4..start+8].try_into().unwrap()) as usize;
            let samples = wav[start+8..start+8+len].chunks_exact(2)
                .map(|p| i16::from_le_bytes([p[0], p[1]]) as f32 / 32768.);
            let audio: Vec<_> = std::iter::repeat_n(0.0005, 8000).chain(samples)
                .chain(std::iter::repeat_n(0.0005, 24000)).collect();
            app.dictate(true);
            for block in audio.chunks(512) {
                app.audio(block, 16000);
            }
            loop {
                let e = next();
                assert_ne!(e["kind"], "missed", "{e}");
                if e["kind"] == "transcript" {
                    eprintln!("{expected} -> {}", e["value"]);
                    if norm(e["value"].as_str().unwrap()) != norm(expected) { misses.push(key.to_owned()); }
                }
                if e["verb"] == "type" || e["cmd"] == "halt" { break }
            }
        }
        assert!(misses.is_empty(), "{misses:?}");
    }

    use super::*;
    #[test]
    fn barge_in_hushes_once_and_an_empty_final_is_visible() {
        struct Desk(mpsc::Sender<Value>);
        impl Host for Desk {
            fn emit(&self, event: Value) { self.0.send(event).unwrap(); }
            fn native(&self, command: Value) -> Result<Value> {
                self.emit(command);
                Ok(json!(true))
            }
            fn pcm(&self, _: &[f32]) -> f64 { unreachable!() }
        }
        let (tx, rx) = mpsc::channel();
        let home = std::env::temp_dir().join(format!("flash-barge-{}", std::process::id()));
        let app = Runtime::new(Arc::new(Desk(tx)), home);
        let mut utterance = Utterance::default();
        app.partial("actually", &mut utterance, true);
        assert!(!utterance.barged);
        app.partial("actually open", &mut utterance, true);
        app.partial("actually open Notes", &mut utterance, true);
        app.finish(None, &mut utterance);
        let events: Vec<_> = rx.try_iter().collect();
        assert_eq!(events.iter().filter(|e| e["cmd"] == "silence").count(), 1);
        assert_eq!(events.iter().filter(|e| e["kind"] == "missed").count(), 1);
        assert!(!events.iter().any(|e| e["kind"] == "begin"));

        app.mic.store(true, Ordering::Release);
        // Stop while Flash speaks: voice and work end on the partial, before the sentence does.
        let mut utterance = Utterance { stops: app.stops.load(Ordering::Acquire), ..Utterance::default() };
        let before = utterance.stops;
        app.partial("stop", &mut utterance, true);
        assert_eq!(app.stops.load(Ordering::Acquire), before + 1);
        // The same word arriving as the final transcript does not stop twice.
        app.finish(Some("Stop.".into()), &mut utterance);
        assert_eq!(app.stops.load(Ordering::Acquire), before + 1);
        let events: Vec<_> = rx.try_iter().collect();
        assert!(events.iter().any(|e| e["cmd"] == "silence") && events.iter().any(|e| e["cmd"] == "halt"));
        let utterance = Utterance::default();
        // A revised transcript after a stop must never run on the next task.
        app.stop(None);
        app.dictate(true);
        app.heard("open Notes", Instant::now(), utterance.stops).unwrap();
        let events: Vec<_> = rx.try_iter().collect();
        assert!(events.iter().any(|e| e["kind"] == "ignored"));
        assert!(!events.iter().any(|e| e["cmd"] == "act"));
    }

    #[test]
    fn processed_echo_needs_a_contiguous_match() {
        let said = "I can open Safari, then Notes.";
        assert!(repeats_phrase("Open Safari.", said));
        assert!(!repeats_phrase("open Notes", said));
        assert!(!repeats_phrase("open Safari instead", said));
        assert!(!repeats_phrase("", said));
    }
    #[test]
    fn only_someone_else_interrupts_flash() {
        let own = "I opened Chrome and scrolled the feed. The top post is about a new launch";
        assert!(!someone_else("opened chrome and scrolled the feet the top post", own));
        assert!(!someone_else("the top post is about a new lunch okay", own));
        assert!(someone_else("actually open my email instead", own));
        assert!(!someone_else("yes", own), "One word is never enough");
    }
    #[test]
    fn a_closing_stop_quiets_speech() {
        assert!(heard_stop("the top post is stop."));
        assert!(!heard_stop("stop the music"));
    }
}

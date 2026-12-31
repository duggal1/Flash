//! The two resident voice threads. The microphone never waits for the network or the screen.
use super::*;

/// Speakers and room keep Flash's last words audible for a moment after they finish.
const OWN_VOICE: Duration = Duration::from_millis(350);
/// Keep the long-answer buffer for cold starts and CPU contention.
const CUSHION_SAMPLES: usize = 6_000;
pub(super) const COMPLETION: &str = "Done.";
pub(super) const OPENING: &str = "I'm opening the page.";
pub(super) const LOCATING: &str = "I'm locating the matching item.";
pub(super) const READING: &str = "I'm reading through the page.";
pub(super) const FILLING: &str = "I'm filling in the text.";
pub(super) const RUNNING: &str = "I'm running the command.";
/// Seconds without a new word that end a sentence when the room is not quiet. Words arrive every 320 ms.
const SETTLED: f64 = 1.1;
/// Going on within this long of a pause continues the same sentence.
const BREATH: Duration = Duration::from_secs(5);
/// How soon after a sentence more words still belong to it, once its work has begun.
const GOES_ON: Duration = Duration::from_millis(2500);
/// Seconds of sound without a single word before it counts as the room.
const WORDLESS: f64 = 2.5;

/// True when a word arrived that Flash is not saying itself, so the person is talking.
fn another_voice(heard: &str, uttered: &str) -> bool {
    let words = |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    let own = words(uttered);
    let all = words(heard);
    // Two words in an order of their own are theirs too. One shared word may be an echo.
    all.iter().any(|w| !own.contains(w)) || all.len() >= 2 && !repeats_phrase(heard, uttered)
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

/// Quiet between two tasks that both have something to say.
const TURN: Duration = Duration::from_millis(250);

/// One voice for every task. Whoever is speaking finishes, then the next one in line starts.
#[derive(Default)]
struct Floor {
    line: VecDeque<Phrase>,
    holder: Option<u64>,
}
impl Floor {
    /// `sounding` is true while the last words are still heard. `None` when nobody can speak any more.
    fn next(&mut self, rx: &Receiver<Phrase>, sounding: impl Fn() -> bool) -> Option<Phrase> {
        loop {
            // A final report supersedes progress that has not started playing.
            for incoming in rx.try_iter() {
                self.line.retain(|p| !p.progress || p.task != incoming.task);
                self.line.push_back(incoming);
            }
            if let Some(n) = self.line.iter().position(|p| Some(p.task) == self.holder) { return self.line.remove(n); }
            if self.line.is_empty() {
                self.line.push_back(rx.recv().ok()?);
            } else if sounding() {
                // More of the same answer may still arrive, and it goes first.
                thread::sleep(Duration::from_millis(15));
            } else {
                let next = self.line.pop_front()?;
                self.holder = Some(next.task);
                return Some(next);
            }
        }
    }
}

impl Runtime {
    /// Says `text` after whatever is already queued.
    pub fn speak(&self, task: u64, text: &str) {
        self.enqueue(task, text, false);
    }
    pub(super) fn enqueue(&self, task: u64, text: &str, progress: bool) -> bool {
        let words = speech::spoken(text);
        if words.is_empty() { return false; }
        let epoch = self.epoch.load(Ordering::Acquire);
        let failed = |why: &str| {
            crate::trace::note_for(task, "unsaid", json!({"words":words,"progress":progress,"why":why}));
            false
        };
        if !self.spoken.load(Ordering::Acquire) { return failed("spoken replies are off"); }
        let speaker = self.speaker.lock().unwrap().clone();
        let Some(tx) = speaker else { return failed("speaker unavailable"); };
        let cancelled = self.jobs.lock().unwrap().get(&task).cloned();
        if tx.try_send(Phrase { cancelled, queued: Instant::now(), progress, task, epoch, words: words.clone(), preview: None }).is_err() {
            self.emit(task, "audio", "Voice output could not be queued.");
            return failed("the voice is too far behind");
        }
        true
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
                    ["Zoey", "Harper", "Juniper", "Everly", "Bryony"][voice]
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
    fn play(&self, data: &[f32]) -> bool {
        if data.is_empty() {
            return true;
        }
        let left = self.host.pcm(data);
        if !left.is_finite() || left < 0. {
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
        // Initialize the lazy synthesis kernels before advertising readiness. Never
        // route the warmup buffer to the device or the echo transcript.
        // Keep the standard completion in the selected voice. A CPU spike
        // at the end of a task should not delay this acknowledgement.
        let warm_voice = self.voice.load(Ordering::Acquire);
        let mut completion = Vec::new();
        voice.run(COMPLETION, warm_voice, &mut |pcm| {
            completion.extend_from_slice(pcm);
            true
        })?;
        let audible_completion = completion.iter().any(|s| s.abs() > 0.0001);
        // Only short, fully synthesized announcements are reused. Never cache answers,
        // previews, a cancelled stream, or another voice's rendition under the same key.
        let mut announcements: VecDeque<(usize, String, Vec<f32>)> = VecDeque::new();
        self.emit(0, "speak", json!({"ready":true}));
        let mut floor = Floor::default();
        // Use idle time after readiness for the five fixed action descriptions.
        // Yield on the next chunk if real speech arrives. Never play a partial render.
        for words in [OPENING, LOCATING, READING, FILLING, RUNNING] {
            if !self.spoken.load(Ordering::Acquire) || self.voice.load(Ordering::Acquire) != warm_voice { break; }
            let mut pcm = Vec::new();
            let mut interrupted = false;
            let result = voice.run(words, warm_voice, &mut |chunk| {
                match rx.try_recv() {
                    Ok(request) => floor.line.push_back(request),
                    Err(mpsc::TryRecvError::Disconnected) => (),
                    Err(mpsc::TryRecvError::Empty) => {
                        pcm.extend_from_slice(chunk);
                        return true;
                    }
                }
                interrupted = true;
                false
            });
            if interrupted || result.is_err() { break; }
            if pcm.iter().any(|s| s.abs() > 0.0001) {
                announcements.push_back((warm_voice, words.into(), pcm));
            }
        }
        while let Some(phrase) = floor.next(&rx, || self.speaking(TURN)) {
            let unsaid = |why: &str| crate::trace::note_for(phrase.task, "unsaid", json!({"words":phrase.words,"progress":phrase.progress,"why":why,"waited_ms":phrase.queued.elapsed().as_millis() as u64}));
            // A task can finish during synthesis or while a device reopens.
            // Discard stale progress up to the first accepted buffer. After that,
            // let the sentence finish unless the person interrupts it.
            let begun = std::cell::Cell::new(false);
            let valid = || (phrase.preview.is_some() || self.spoken.load(Ordering::Acquire))
                && self.epoch.load(Ordering::Acquire) == phrase.epoch
                && !phrase.cancelled.as_ref().is_some_and(|stop| stop.load(Ordering::Acquire))
                && (!phrase.progress || begun.get()
                    || (phrase.queued.elapsed() <= Duration::from_millis(1200)
                        && self.jobs.lock().unwrap().contains_key(&phrase.task)));
            if !valid() {
                unsaid("interrupted or no longer current");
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
            // A live queue already cushions the next sentence. Do not wait
            // for an extra 750 ms of audio while the preceding one runs dry.
            let continuing = self.speaking(Duration::ZERO);
            let mut held = Vec::with_capacity(CUSHION_SAMPLES);
            // Remember only phrases that actually reach playback, including previews.
            let mut reported = false;
            let mut failed = false;
            let mut audible = None;
            let mut samples_played = 0;
            let spoken = |audible: Option<u64>, samples: usize, cached: bool, cut: bool, failed: Option<&str>| crate::trace::note_for(phrase.task, "voice", json!({
                "words":phrase.words, "voice":VOICES[speaker], "progress":phrase.progress, "queued_ms":crate::trace::clock(phrase.queued), "started_ms":crate::trace::clock(started),
                "audible_ms":audible, "made_ms":started.elapsed().as_millis() as u64, "seconds":samples as f64 / 24_000., "cached":cached, "cut":cut, "failed":failed}));
            let mut play = |pcm: &[f32]| {
                if !valid() { return false; }
                // It is heard once everything already queued has played out.
                let turn = self.playback.lock().unwrap().map_or(Instant::now(), |end| end.max(Instant::now()));
                let mut accepted = self.play(pcm);
                if !accepted && !begun.get() {
                    if !valid() { return false; }
                    // A device can reopen during the first buffer. Only a rejected
                    // buffer is safe to retry. Never replay audio accepted earlier.
                    thread::sleep(Duration::from_millis(20));
                    if !valid() { return false; }
                    accepted = self.play(pcm);
                }
                if !accepted { self.emit(phrase.task, "audio", "The speaker stopped working."); }
                if accepted && !begun.replace(true) && valid() {
                    let continuous = self.speaking(OWN_VOICE);
                    let mut recent = self.uttered.lock().unwrap();
                    if !continuous { recent.clear(); }
                    recent.push(' ');
                    recent.push_str(&phrase.words);
                    let extra = recent.len().saturating_sub(1200);
                    if let Some((cut, _)) = recent.char_indices().find(|(i, _)| *i >= extra) {
                        recent.drain(..cut);
                    }
                }
                failed |= !accepted;
                if accepted { samples_played += pcm.len(); }
                if accepted && !reported && pcm.iter().any(|s| s.abs() > 0.0001) {
                    reported = true;
                    if !phrase.progress && phrase.task != 0 && valid() {
                        let mut told = self.told.lock().unwrap();
                        told.push_back((phrase.task, phrase.words.clone(), Instant::now()));
                        while told.len() > 6 { told.pop_front(); }
                    }
                    audible = crate::trace::clock(turn);
                    self.emit(phrase.task, "timing", json!({"first_pcm_ms":phrase.queued.elapsed().as_millis(),"progress":phrase.progress}));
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
            let cushion = if phrase.progress { 1440 } else { CUSHION_SAMPLES };
            let ready = if phrase.progress {
                announcements.iter().find(|(v, words, _)| *v == speaker && *words == phrase.words)
                    .map(|(_, _, samples)| samples)
            } else if phrase.preview.is_none() && speaker == warm_voice && audible_completion && phrase.words == COMPLETION {
                Some(&completion)
            } else {
                None
            };
            if let Some(samples) = ready {
                for block in samples.chunks(4800) {
                    if !play(block) { break; }
                }
                if reported && !failed && valid() {
                    self.emit(phrase.task, "timing", json!({"synthesis_ms":0, "cached":true}));
                }
                spoken(audible, samples_played, true, !valid(), failed.then_some("the speaker did not take the sound"));
                continue;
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
                    let fast = held.len() >= 1920 && started.elapsed().as_secs_f64() * 96_000. < held.len() as f64;
                    if !fast && (held.len() < cushion
                        || (!continuing && held.len() < 3 * cushion
                            && started.elapsed() > Duration::from_micros(cushion as u64 * 1000000 / 48000)))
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
            spoken(audible, samples_played, false, !valid(), result.as_ref().err().map(String::as_str).or(failed.then_some("the speaker did not take the sound")));
            if let Err(e) = result {
                self.emit(phrase.task, "audio", e)
            } else if valid() && !failed && !reported {
                self.emit(phrase.task, "audio", "The voice produced no audible samples.")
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
                let pending = self.question.lock().unwrap().is_some();
                ear.boundary(self, pending);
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
            // A noisy room never goes quiet. A sentence also ends when its words have stopped, and
            // a sound without any words is let go, so nobody ever waits for silence.
            // Pre-roll is decoder context. It predates this onset, so it cannot
            // be charged against the time the recognizer has to hear a word.
            utterance.still += data.len();
            if edge != Edge::Start { utterance.loudest = utterance.loudest.max(level); }
            let limit = if utterance.words.is_empty() { WORDLESS } else { SETTLED };
            let settled = utterance.still as f64 / rate as f64 >= limit;
            let end = edge == Edge::End || settled;
            // When their voice, or in a noisy room their last new word, ended.
            let hushed = if edge == Edge::End { detector.silent as usize } else { utterance.still };
            let hushed = frame.at.checked_sub(Duration::from_secs_f64(hushed as f64 / rate as f64)).unwrap_or(frame.at);
            if settled { detector.settle(); }
            let flush = Instant::now();
            let eligible = !utterance.damaged && !utterance.echo && !utterance.processed
                && !self.dictating.load(Ordering::Acquire) && self.question.lock().unwrap().is_none();
            let text = utterance.endpoint.feed(input, rate, detector.silent, end, eligible,
                |audio, finish| ear.push(self, audio, rate, finish))?;
            ring.clear();
            if self.mic_gen.load(Ordering::Acquire) != last {
                continue;
            }
            if !end {
                if !utterance.previewed && utterance.prepared > 0 && !self.reviewing() && detector.silent >= rate as u32 * 150 / 1000
                    && !speaking && !self.dictating.load(Ordering::Acquire) && !self.paused.load(Ordering::Acquire) && self.hearing()
                    && self.question.lock().unwrap().is_none() && self.live.lock().unwrap().is_empty() {
                    utterance.previewed = true;
                    let app = Arc::downgrade(self);
                    let stops = utterance.stops;
                    thread::spawn(move || {
                        if let Some(app) = app.upgrade().filter(|a| a.hearing() && a.stops.load(Ordering::Acquire) == stops) {
                            let _ = app.host.native(json!({"cmd":"prepare_read"}));
                        }
                    });
                }
                if let Some(t) = text {
                    if t != utterance.words {
                        if utterance.words.is_empty() { utterance.first_word = Some(Instant::now()); }
                        utterance.words.clone_from(&t);
                        utterance.still = 0;
                    }
                    self.partial(&t, &mut utterance, speaking);
                }
                continue;
            }
            self.emit(0, "timing", json!({"asr_flush_ms":flush.elapsed().as_millis(),
                "asr_overlap_ms":utterance.endpoint.work.as_millis(),
                "asr_replayed":utterance.endpoint.replayed,
                "asr_ready_ms":flush.elapsed().as_millis() + flush.saturating_duration_since(frame.at).as_millis(),
                "boundary":if edge==Edge::End {"quiet"} else if utterance.words.is_empty() {"wordless"} else {"settled"},
                "endpoint_queue_ms":flush.saturating_duration_since(frame.at).as_millis()}));
            if crate::trace::on() {
                let clock = |at: Instant| crate::trace::clock(at);
                crate::trace::note_for(0, "heard", json!({"text":text, "began_ms":clock(utterance.started), "first_word_ms":utterance.first_word.and_then(clock),
                    "silent_ms":clock(hushed), "ended_ms":clock(frame.at), "ready_ms":clock(Instant::now()), "late_ms":flush.saturating_duration_since(frame.at).as_millis() as u64,
                    "ended_by":if edge == Edge::End { "quiet" } else { "no new words" }, "loudest":utterance.loudest, "rate":rate,
                    "over_flash":utterance.echo || utterance.processed, "interrupted_flash":utterance.barged, "damaged":utterance.damaged, "joined_to":utterance.before}));
            }
            if !ear.failed {
                self.finish(text, &mut utterance);
            }
            *self.partial_at.lock().unwrap() = None;
            utterance = Utterance::default();
        }
        Ok(())
    }

    /// Words still arriving. The first one silences Flash, whatever it is.
    fn partial(self: &Arc<Self>, t: &str, utterance: &mut Utterance, speaking: bool) {
        utterance.heard |= !t.trim().is_empty();
        if utterance.echo && someone_else(t, &self.uttered.lock().unwrap()) {
            utterance.echo = false;
        }
        if utterance.stops != self.stops.load(Ordering::Acquire) { return; }
        if utterance.echo || (utterance.processed && repeats_phrase(t, &self.uttered.lock().unwrap())) {
            return;
        }
        if utterance.heard && !self.dictating.load(Ordering::Acquire) {
            *self.partial_at.lock().unwrap() = Some(Instant::now());
        }
        if self.reviewing() {
            if utterance.heard && utterance.hold.is_none() {
                utterance.hold = self.reviews.lock().unwrap().as_ref().map(|r|r.speaking());
            }
            if speaking && !utterance.barged && another_voice(t,&self.uttered.lock().unwrap()) {
                utterance.barged = true;
                self.hush();
            }
            self.emit(0,"partial",t);
            return;
        }
        // They only paused. The part that was sent comes back, and runs once with the rest.
        if !utterance.joined {
            utterance.joined = true;
            utterance.before = self.take_back(utterance.started);
            if utterance.before.is_empty() { utterance.onto = self.going_on(utterance.started); }
        }
        // They are talking over Flash: it goes quiet at once and listens. Work goes on.
        if speaking && !utterance.barged && another_voice(t, &self.uttered.lock().unwrap()) {
            utterance.barged = true;
            self.interrupt();
        }
        // Planner sessions open while the rest of the sentence arrives. Nothing acts on a partial.
        if utterance.prepared == 0 && utterance.heard && self.hearing() {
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
            utterance.prepared = 2;
            self.prepare(utterance.prepared);
        }
        // A long sentence may hold several tasks. Only its length counts here, never its words.
        let room = (2 + t.split_whitespace().count() / 6).min(self.workers);
        if utterance.prepared > 0 && room > utterance.prepared {
            utterance.prepared = room;
            self.prepare(room);
        }
        self.emit(0, "partial", format!("{} {t}", utterance.before).trim());
    }

    /// The last request, if they went on talking before anything was done about it.
    fn take_back(&self, started: Instant) -> String {
        let live = self.live.lock().unwrap();
        let mut last = self.last_said.lock().unwrap();
        let Some(said) = last.as_ref() else { return String::new() };
        // A room that never stops talking must not grow one endless request.
        if said.words.split_whitespace().count() > 80 { return String::new(); }
        if said.worked || started.saturating_duration_since(said.at) > BREATH || said.spoke.is_some_and(|at| at < started) { return String::new(); }
        let words = last.take().unwrap().words;
        if let Some(task) = live.iter().find(|t| t.asked(&words)) {
            if let Some(flag) = self.jobs.lock().unwrap().get(&task.id()) { flag.store(true, Ordering::Release); }
        }
        drop((live, last));
        self.wake_tasks();
        words
    }

    /// The request they were still saying when it already began to work. The rest of that sentence belongs
    /// to it: as a request of its own it knew half the story, and opened the same things a second time.
    fn going_on(&self, started: Instant) -> Option<u64> {
        let live = self.live.lock().unwrap();
        let last = self.last_said.lock().unwrap();
        let said = last.as_ref().filter(|s| s.worked && started.saturating_duration_since(s.at) < GOES_ON)?;
        live.iter().find(|t| t.asked(&said.words) && !t.scrolls()).map(|t| t.id())
    }

    /// The sentence ended. It runs, or the card says why it did not. Never silence.
    fn finish(self: &Arc<Self>, text: Option<String>, utterance: &mut Utterance) {
        let before = std::mem::take(&mut utterance.before);
        if utterance.damaged && text.as_deref().is_none_or(|t| t.trim().is_empty()) {
            self.emit(0, "partial", "");
            self.emit(0, "missed", "Incomplete command. Please repeat.");
            return;
        }
        let Some(t) = text.filter(|t| !t.trim().is_empty()) else {
            if !before.is_empty() {
                let _ = self.heard(&before, utterance.started, utterance.stops);
                return;
            }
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
        let leak = utterance.processed && repeats_phrase(&t, &self.uttered.lock().unwrap());
        if utterance.echo || leak {
            self.emit(0, "partial", "");
            self.emit(0, "ignored", json!({"text": t, "why": "Flash's own voice"}));
            return;
        }
        // One transcript per decoder final. Only the pill and planner need
        // the request assembled across pauses.
        let request = format!("{before} {t}").trim().to_owned();
        self.host.emit(json!({"id":0, "kind":"transcript", "value":t, "request":request}));
        let t = request;
        if utterance.damaged {
            self.emit(0, "missed", "Incomplete command. Please repeat.");
            return;
        }
        if !self.hearing() {
            return;
        }
        if let Some(task) = utterance.onto.filter(|_| !self.reviewing() && !self.dictating.load(Ordering::Acquire) && !self.paused.load(Ordering::Acquire) && self.question.lock().unwrap().is_none()) {
            if self.steer(task, &t).is_ok() {
                if let Some(last) = self.last_said.lock().unwrap().as_mut() { last.at = Instant::now(); }
                return;
            }
        }
        if let Err(e) = self.heard(&t, utterance.started, utterance.stops) {
            self.emit(0, "missed", e)
        }
    }
}

const EARLY_QUIET_MS: u32 = 200;

// Finish the decoder during the existing quiet window. No speculative text leaves
// this object. If the pause was internal, rebuild the stream once from exact PCM.
#[derive(Default)]
struct Endpoint {
    prefix: Vec<f32>,
    candidate: Option<Option<String>>,
    disabled: bool,
    replayed: bool,
    work: Duration,
}
impl Endpoint {
    fn feed(&mut self, x: &[f32], rate: i32, silence: u32, end: bool, eligible: bool,
            mut decode: impl FnMut(&[f32], bool) -> Result<Option<String>>) -> Result<Option<String>> {
        if self.disabled { return decode(x, end); }
        if self.candidate.is_some() {
            if !eligible || silence == 0 {
                self.disabled = true;
                self.replayed = true;
                self.candidate = None;
                self.prefix.extend_from_slice(x);
                return decode(&std::mem::take(&mut self.prefix), end);
            }
            if end { return Ok(self.candidate.take().flatten()); }
            self.prefix.extend_from_slice(x);
            return Ok(None);
        }
        if !eligible || end || self.prefix.len() + x.len() > 6 * rate as usize {
            self.disabled = true;
            self.prefix = Vec::new();
            return decode(x, end);
        }
        self.prefix.extend_from_slice(x);
        if silence < rate as u32 * EARLY_QUIET_MS / 1000 { return decode(x, false); }
        let started = Instant::now();
        self.candidate = Some(decode(x, true)?);
        self.work = started.elapsed();
        Ok(None)
    }
}

#[cfg(test)]
#[path = "endpoint_tests.rs"]
mod endpoint_tests;

/// One sentence being heard.
struct Utterance {
    endpoint: Endpoint,
    hold: Option<reviews::ReviewSpeech>,
    active: bool,
    started: Instant,
    stops: u64,
    /// Began while Flash talked, without the echo canceller.
    echo: bool,
    /// Overlapped playback with voice processing enabled.
    processed: bool,
    /// They talked over Flash, which went quiet.
    barged: bool,
    heard: bool,
    damaged: bool,
    /// The words so far, and the samples since they last changed.
    words: String,
    still: usize,
    first_word: Option<Instant>,
    loudest: f32,
    /// What they said just before a short pause, taken back to run with this.
    before: String,
    /// The running task this goes on with.
    onto: Option<u64>,
    joined: bool,
    /// How many tasks there are sessions for.
    prepared: usize,
    previewed: bool,
}
impl Default for Utterance {
    fn default() -> Self {
        Self { endpoint: Endpoint::default(), hold: None, active: false, started: Instant::now(), stops: 0, echo: false, processed: false, barged: false, heard: false, damaged: false, words: String::new(), still: 0, first_word: None, loudest: 0., before: String::new(), onto: None, joined: false, prepared: 0, previewed: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_task_finishes_talking_before_the_next_begins() {
        let (tx, rx) = mpsc::channel();
        let say = |task, words: &str| tx.send(Phrase { cancelled: None, queued: Instant::now(), progress: false, task, epoch: 0, words: words.into(), preview: None }).unwrap();
        let (mut line, sounding) = (Floor::default(), std::cell::Cell::new(0));
        say(1, "a1"); say(2, "b1"); say(1, "a2"); say(2, "b2");
        let mut order = vec![];
        for n in 0..5 {
            // The last sentence of task 1 arrives while its first ones are still heard.
            if n == 2 { sounding.set(3); }
            let next = line.next(&rx, || { if sounding.get() == 2 { say(1, "a3"); } sounding.set(sounding.get() - 1); sounding.get() > 0 }).unwrap();
            order.push(next.words);
        }
        assert_eq!(order, ["a1", "a2", "a3", "b1", "b2"]);
    }
    #[test]
    #[ignore = "requires pinned Phonon and a silent output sink"]
    fn finished_progress_never_retries_on_a_reopening_speaker() {
        struct Reopening(mpsc::Sender<Value>, Mutex<Receiver<()>>, AtomicBool);
        impl Host for Reopening {
            fn emit(&self, event: Value) { let _ = self.0.send(event); }
            fn native(&self, _: Value) -> Result<Value> { Ok(json!(true)) }
            fn pcm(&self, _: &[f32]) -> f64 {
                if self.2.swap(false, Ordering::AcqRel) {
                    self.emit(json!({"kind":"reopening"}));
                    self.1.lock().unwrap().recv_timeout(Duration::from_secs(10)).unwrap();
                    return -1.;
                }
                0.
            }
        }
        let (tx, rx) = mpsc::channel();
        let (resume, suspended) = mpsc::channel();
        let host = Arc::new(Reopening(tx, Mutex::new(suspended), AtomicBool::new(true)));
        let app = Runtime::new(host, std::env::var_os("FLASH_MODELS").unwrap().into());
        app.settings("zoey", 70, true).unwrap();
        app.start_voice("speak".into());
        let next = || rx.recv_timeout(Duration::from_secs(30)).unwrap();
        while next()["value"]["ready"] != true {}
        app.jobs.lock().unwrap().insert(1, Arc::new(AtomicBool::new(false)));
        assert!(app.enqueue(1, "Checking the page.", true));
        while next()["kind"] != "reopening" {}
        app.jobs.lock().unwrap().remove(&1);
        app.speak(1, COMPLETION);
        resume.send(()).unwrap();
        loop {
            let event = next();
            assert_ne!(event["kind"], "audio", "{event}");
            if event["value"]["first_pcm_ms"].is_number() {
                assert_eq!(event["value"]["progress"], false);
                break;
            }
        }
    }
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
            let mut transcript = None;
            loop {
                let e = next();
                assert_ne!(e["kind"], "missed", "{e}");
                if e["kind"] == "transcript" {
                    transcript = Some(e["value"].as_str().unwrap().to_owned());
                    eprintln!("{expected} -> {}", e["value"]);
                    if norm(e["value"].as_str().unwrap()) != norm(expected) { misses.push(key.to_owned()); }
                }
                assert_ne!(e["cmd"], "halt", "dictation must not stop unrelated tasks");
                if e["kind"] == "dictating" && e["value"] == false {
                    assert!(control::stop(expected), "unexpected end of dictation: {expected}");
                    assert!(control::stop(&transcript.unwrap()));
                    assert!(!app.dictating.load(Ordering::Acquire));
                    break;
                }
                if e["verb"] == "type" {
                    assert!(!control::stop(expected), "typed the dictation escape");
                    assert_eq!(e["text"], format!("{} ", transcript.unwrap()));
                    break;
                }
            }
        }
        assert!(misses.is_empty(), "{misses:?}");
    }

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
        // Its own words leaking back never silence it. The first word of theirs does, whatever it is.
        app.uttered.lock().unwrap().push_str("The top post is new");
        app.partial("the top", &mut utterance, true);
        assert!(!utterance.barged);
        app.partial("actually", &mut utterance, true);
        assert!(utterance.barged);
        app.partial("actually open", &mut utterance, true);
        app.partial("actually open Notes", &mut utterance, true);
        app.finish(None, &mut utterance);
        let events: Vec<_> = rx.try_iter().collect();
        assert_eq!(events.iter().filter(|e| e["cmd"] == "silence").count(), 1);
        assert_eq!(events.iter().filter(|e| e["kind"] == "missed").count(), 1);
        assert!(!events.iter().any(|e| e["kind"] == "begin"));

        // A lost second fragment must never dispatch the earlier half.
        app.dictate(true);
        for text in [None, Some(" ".to_owned()), Some("partial".to_owned())] {
            let mut damaged = Utterance {
                before: "incomplete request".into(), damaged: true,
                stops: app.stops.load(Ordering::Acquire), ..Utterance::default()
            };
            app.finish(text, &mut damaged);
            let events: Vec<_> = rx.try_iter().collect();
            assert!(events.iter().any(|e| e["kind"] == "missed"));
            assert!(!events.iter().any(|e| e["cmd"] == "act" || e["kind"] == "begin"));
        }
        app.dictate(false);

        // Three fragments with two long pauses preserve the whole request until it acts.
        let mut words = String::from("could you");
        for next in ["open", "Notes"] {
            *app.last_said.lock().unwrap() = Some(LastSaid {
                words: words.clone(), at: Instant::now() - Duration::from_secs(4), spoke: None, worked: false,
            });
            let first = app.take_back(Instant::now());
            assert_eq!(first, words);
            assert!(app.take_back(Instant::now()).is_empty());
            words = format!("{first} {next}");
        }
        assert_eq!(words, "could you open Notes");
        app.mic.store(true, Ordering::Release);
        // "Stop" is a word like any other: the voice ends on the partial, running work does not.
        let mut utterance = Utterance { stops: app.stops.load(Ordering::Acquire), ..Utterance::default() };
        let before = utterance.stops;
        app.partial("stop", &mut utterance, true);
        assert_eq!(app.stops.load(Ordering::Acquire), before);
        let events: Vec<_> = rx.try_iter().collect();
        assert!(events.iter().any(|e| e["cmd"] == "silence") && !events.iter().any(|e| e["cmd"] == "halt"));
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
    fn transcript_counts_each_fragment_once_and_preserves_the_joined_request() {
        struct Desk(mpsc::Sender<Value>);
        impl Host for Desk {
            fn emit(&self, event: Value) { let _ = self.0.send(event); }
            fn native(&self, _: Value) -> Result<Value> { Ok(json!(true)) }
            fn pcm(&self, _: &[f32]) -> f64 { unreachable!() }
        }
        let (tx, rx) = mpsc::channel();
        let app = Runtime::new(Arc::new(Desk(tx)), std::env::temp_dir());
        let mut utterance = Utterance { before: "show me".into(), ..Utterance::default() };
        app.finish(Some("that report".into()), &mut utterance);
        let events: Vec<_> = rx.try_iter().filter(|e| e["kind"] == "transcript").collect();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["value"], "that report");
        assert_eq!(events[0]["request"], "show me that report");
        assert!(utterance.before.is_empty());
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
    fn the_first_word_of_theirs_counts_and_an_echo_never_does() {
        let own = "I opened Chrome. The top post is about a new launch.";
        for said in ["wait", "stop", "no", "hey", "open Chrome"] { assert!(another_voice(said, own), "{said}"); }
        for echo in ["", "the", "The top post", "a new launch"] { assert!(!another_voice(echo, own), "{echo}"); }
    }
}

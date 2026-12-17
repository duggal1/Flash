//! The two resident voice threads. The microphone never waits for the network or the screen.
use super::*;

/// Speakers and room keep Flash's last words audible for a moment after they finish.
const OWN_VOICE: Duration = Duration::from_millis(350);
/// Said the moment a request is heard, so nobody waits in silence for the model.
const ACKS: [&str; 3] = ["On it.", "Got it.", "Sure, on it."];
const ACK_ORDER: [usize; 5] = [0, 1, 0, 2, 0];

/// Speech kept queued ahead of the speaker before more is let out: 250 ms.
const CUSHION: f64 = 0.25;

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

impl Runtime {
    /// Says `text` after whatever is already queued.
    pub fn speak(&self, task: u64, text: &str) {
        self.queue(task, text, false)
    }
    /// A request was heard. A question is answered instead, and a lone word may be nothing.
    pub(super) fn acknowledge(&self, words: &str) {
        if words.split_whitespace().count() < 2 || words.trim_end().ends_with('?') {
            return;
        }
        let n = ACK_ORDER[self.acks.fetch_add(1, Ordering::AcqRel) % ACK_ORDER.len()];
        self.queue(0, ACKS[n], true)
    }
    fn queue(&self, task: u64, text: &str, ack: bool) {
        let words = speech::spoken(text);
        if words.is_empty() || !self.spoken.load(Ordering::Acquire) {
            return;
        }
        let epoch = self.epoch.load(Ordering::Acquire);
        if let Some(tx) = self.speaker.lock().unwrap().as_ref() {
            {
                let mut uttered = self.uttered.lock().unwrap();
                uttered.push(' ');
                uttered.push_str(&words);
                let extra = uttered.len().saturating_sub(1200);
                if let Some((cut, _)) = uttered.char_indices().find(|(i, _)| *i >= extra) {
                    uttered.drain(..cut);
                }
            }
            let _ = tx.try_send(Phrase { task, epoch, words, preview: None, ack });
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
                task: 0,
                epoch: self.epoch.load(Ordering::Acquire),
                words: format!(
                    "Hi, I'm {}. Tell me what you need, and I'll get it done.",
                    if voice == 0 { "Zoey" } else { "Harper" }
                ),
                preview: Some(voice),
                ack: false,
            })
            .map_err(|_| "The voice is busy. Try again.".into())
    }

    /// True while queued speech is still playing, or ended less than `after` ago.
    pub(super) fn speaking(&self, after: Duration) -> bool {
        self.playback.lock().unwrap().is_some_and(|end| Instant::now() < end + after)
    }
    /// Seconds of speech still queued.
    fn left(&self) -> f64 {
        let end = *self.playback.lock().unwrap();
        end.map_or(0., |end| end.saturating_duration_since(Instant::now()).as_secs_f64())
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

    pub(super) fn talk(&self) -> Result<()> {
        let folder = assets::install(&self.root, "speak", |done, total, downloading| {
            self.emit(0, "speak", json!({"done":done,"total":total,"downloading":downloading}))
        })?;
        self.emit(0, "speak", json!({"loading":true}));
        let mut voice = Voice::open(&folder)?;
        // Making these also warms the voice.
        let mut acks = vec![];
        for n in 0..VOICES.len() {
            for words in ACKS {
                let mut pcm = vec![];
                voice.run(words, n, &mut |x| {
                    pcm.extend_from_slice(x);
                    true
                })?;
                acks.push(pcm);
            }
        }
        let (tx, rx) = mpsc::sync_channel::<Phrase>(64);
        *self.speaker.lock().unwrap() = Some(tx);
        self.emit(0, "speak", json!({"ready":true}));
        for phrase in rx {
            let valid = || self.epoch.load(Ordering::Acquire) == phrase.epoch;
            if !valid() {
                continue;
            }
            if let Some(n) = phrase.preview {
                self.emit(0, "preview", VOICES[n]);
            }
            let speaker = phrase.preview.unwrap_or_else(|| self.voice.load(Ordering::Acquire));
            if phrase.ack {
                let n = ACKS.iter().position(|a| *a == phrase.words).unwrap_or(0);
                self.play(0, &acks[speaker * ACKS.len() + n]);
                continue;
            }
            // Synthesis runs several times faster than speech, so the whole phrase is queued
            // almost at once and nothing else can make it stutter. A slow first moment is
            // absorbed by holding the start until a short cushion is ready.
            let mut held = Vec::new();
            let mut flowing = false;
            let result = voice.run(&phrase.words, speaker, &mut |data| {
                if !valid() {
                    return false;
                }
                if !flowing {
                    held.extend_from_slice(data);
                    if (held.len() as f64 / 24000.) + self.left() < CUSHION {
                        return true;
                    }
                    flowing = true;
                    return self.play(phrase.task, &std::mem::take(&mut held));
                }
                data.is_empty() || self.play(phrase.task, data)
            });
            if result.is_ok() && !held.is_empty() && valid() {
                self.play(phrase.task, &held);
            }
            if let Err(e) = result {
                self.emit(phrase.task, "audio", e)
            }
            if phrase.preview.is_some() {
                self.emit(0, "preview", "");
            }
        }
        Ok(())
    }

    pub(super) fn listen(self: &Arc<Self>) -> Result<()> {
        // A fixed queue absorbs initial model warmup. Never execute stale audio.
        let (tx, rx) = mpsc::sync_channel::<Frame>(1024);
        *self.listener.lock().unwrap() = Some(tx);
        let mut ear = recognition::Recognition::load(self)?;
        self.emit(0, "listen", json!({"ready":true}));
        // Words spoken while a cold start loads still count. Later, old audio never runs.
        let ready = Instant::now();
        let mut echo = false;
        let mut utterance_start = Instant::now();
        let mut detector = Detector::default();
        let mut ring = VecDeque::<f32>::new();
        let mut last = 0;
        let mut old_rate = 0;
        let mut active = false;
        let mut meter = Instant::now();
        let mut lost_audio = false;
        let mut quiet = 0;
        while let Ok(frame) = rx.recv() {
            if !active {
                self.talking.store(false, Ordering::Release);
            }
            if frame.generation != self.mic_gen.load(Ordering::Acquire)
                || frame.at.elapsed() > Duration::from_secs(if frame.at < ready { 11 } else { 3 })
            {
                // Only an unfinished sentence is worth interrupting anyone about.
                lost_audio |= active;
                quiet = 0;
                continue;
            }
            if last != frame.generation || old_rate != frame.rate {
                if active {
                    ear.reset(self)?;
                    self.emit(0, "partial", "");
                    lost_audio = true;
                    quiet = 0;
                }
                last = frame.generation;
                old_rate = frame.rate;
                active = false;
                ring.clear();
                detector = Detector::default();
            }
            if !active {
                ear.boundary(self);
            }
            // Flash hears its own voice through the speakers. It never interrupts itself, and
            // once it finishes, the next words start a clean sentence.
            let speaking = self.speaking(OWN_VOICE);
            if active && echo && !speaking {
                ear.reset(self)?;
                self.emit(0, "partial", "");
                detector = Detector::default();
                ring.clear();
                active = false;
            }
            let data = &frame.data[..frame.len];
            let rate = frame.rate;
            let (edge, level) =
                detector.feed(data, rate as u32, self.sensitivity.load(Ordering::Acquire) as f32 / 100.);
            if meter.elapsed().as_millis() > 65 {
                self.emit(0, "level", level);
                meter = Instant::now()
            }
            if lost_audio {
                if active {
                    ear.reset(self)?;
                    self.emit(0, "partial", "");
                }
                active = false;
                ring.clear();
                quiet = if level < 0.24 { quiet + data.len() } else { 0 };
                if quiet >= rate as usize / 4 {
                    lost_audio = false;
                    detector = Detector::default();
                    self.notice("Audio was interrupted. Please repeat.");
                }
                continue;
            }
            if !active {
                ring.extend(data);
                while ring.len() > rate as usize / 3 {
                    ring.pop_front();
                }
                if edge != Edge::Start {
                    continue;
                }
                // Include the entire pre-roll. A late decoder must never let old words
                // answer a newer question.
                utterance_start = frame
                    .at
                    .checked_sub(Duration::from_secs_f64(ring.len() as f64 / rate as f64))
                    .unwrap_or(frame.at);
                // Starting to talk never cuts Flash off. Only a stop, or words that are clearly
                // somebody talking over it, do.
                echo = speaking;
                active = true;
            }
            let input = if edge == Edge::Start {
                // Supply the streaming encoder with left context even on the first callback.
                let minimum = rate as usize * 320 / 1000;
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
            let text = if end && detector.noisy_tail(rate as u32) {
                ear.finish_in_noise(self, input, rate)?
            } else {
                ear.push(self, input, rate, end)?
            };
            ring.clear();
            if self.mic_gen.load(Ordering::Acquire) == last {
                // Words the Mac itself just played, a video or a call, came in through the
                // microphone. They are not the person talking.
                let text = text.filter(|t| {
                    !(self.playing(utterance_start) && room::replayed(t, &self.played(utterance_start, end)))
                });
                if let Some(t) = text {
                    if echo && someone_else(&t, &self.uttered.lock().unwrap()) {
                        echo = false;
                        self.hush();
                    }
                    if !echo {
                        detector.patient(speech::unfinished(&t));
                        self.talking.store(true, Ordering::Release);
                        self.emit(0, if end { "transcript" } else { "partial" }, &t);
                    } else if heard_stop(&t) {
                        self.hush();
                    }
                    if end && self.hearing() {
                        let word = control::word(&t);
                        if !echo || matches!(word, Some(Word::Stop | Word::Hush | Word::Mute | Word::Pause)) {
                            if let Err(e) = self.heard(&t, utterance_start) {
                                self.notice(&e)
                            }
                        }
                    }
                } else if end {
                    self.emit(0, "partial", "")
                }
            }
            if end {
                active = false;
                self.talking.store(false, Ordering::Release);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

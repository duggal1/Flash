//! What the Mac itself plays: videos, music, calls. It arrives straight from the system, never
//! through the microphone, so Flash can tell it apart from the person: words the Mac just said
//! are not a request. On request the same words become live captions or a transcript.
use super::*;

/// Words the Mac played are kept this long.
const KEEP: Duration = Duration::from_secs(120);
/// A line of played speech ends after this much quiet, or this long at most.
const PAUSE: Duration = Duration::from_millis(450);
const LONGEST: Duration = Duration::from_secs(7);
/// The recogniser for played sound closes after this long without any.
const IDLE: Duration = Duration::from_secs(90);
/// Quieter than this is silence.
const FLOOR: f32 = 0.004;

#[derive(Default)]
pub(super) struct Room {
    pub(super) decoder: Mutex<Option<Ear>>,
    feed: Mutex<Option<SyncSender<(Vec<f32>, i32)>>>,
    /// Finished lines, with when they ended.
    lines: Mutex<VecDeque<(Instant, String)>>,
    /// The line being heard right now.
    partial: Mutex<String>,
    /// When played sound was last louder than silence.
    loud: Mutex<Option<Instant>>,
    /// Counts finished lines, so a caller can wait for the next one.
    finished: AtomicU64,
    flush: AtomicBool,
    pub(super) captions: AtomicBool,
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}
/// True when most of what the microphone heard is what the Mac just played.
pub(super) fn replayed(heard: &str, played: &str) -> bool {
    let all = words(heard);
    if all.is_empty() {
        return false;
    }
    let played: HashSet<String> = words(played).into_iter().collect();
    let same = all.iter().filter(|w| played.contains(*w)).count();
    // Short words like "the" match anything, so one or two words need to match fully.
    if all.len() <= 2 {
        return same == all.len() && all.iter().any(|w| w.len() > 3);
    }
    same * 10 >= all.len() * 6
}

impl Runtime {
    /// Sound the Mac is playing, from the system audio tap. Starts the recogniser when
    /// something is actually playing.
    pub fn sound(self: &Arc<Self>, x: &[f32], rate: i32) {
        if !self.mac_sound.load(Ordering::Acquire) || x.is_empty() || !(8000..=96000).contains(&rate) {
            return;
        }
        crate::trace::played(x, rate);
        let level = (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt();
        if level > FLOOR {
            *self.room.loud.lock().unwrap() = Some(Instant::now());
        }
        let mut feed = self.room.feed.lock().unwrap();
        if feed.is_none() {
            if level <= FLOOR || self.room.decoder.lock().unwrap().is_none() {
                return;
            }
            let (tx, rx) = mpsc::sync_channel(512);
            *feed = Some(tx);
            let app = self.clone();
            thread::spawn(move || {
                if let Err(e) = app.room(rx) {
                    eprintln!("Played sound: {e}");
                }
                *app.room.feed.lock().unwrap() = None;
                app.room.partial.lock().unwrap().clear();
            });
        }
        if let Some(tx) = feed.as_ref() {
            let _ = tx.try_send((x.to_vec(), rate));
        }
    }
    fn room(&self, rx: Receiver<(Vec<f32>, i32)>) -> Result<()> {
        let Some(mut ear) = self.room.decoder.lock().unwrap().as_ref().map(Ear::system_audio) else {
            return Ok(());
        };
        ear.reset()?;
        let (mut began, mut quiet, mut heard) = (None::<Instant>, Instant::now(), Instant::now());
        loop {
            let (data, rate) = match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(block) => block,
                Err(mpsc::RecvTimeoutError::Timeout) => (vec![], 16000),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            };
            if !self.mac_sound.load(Ordering::Acquire) { return Ok(()); }
            let level = if data.is_empty() { 0. } else { (data.iter().map(|s| s * s).sum::<f32>() / data.len() as f32).sqrt() };
            let now = Instant::now();
            if level > FLOOR {
                quiet = now;
                heard = now;
                began.get_or_insert(now);
            } else if began.is_none() && heard.elapsed() > IDLE {
                return Ok(());
            }
            let Some(start) = began else { continue };
            let end = self.room.flush.swap(false, Ordering::AcqRel)
                || now - quiet > PAUSE
                || now - start > LONGEST;
            if !data.is_empty() || end {
                let text = ear.push(&data, rate, end)?;
                if !self.mac_sound.load(Ordering::Acquire) { return Ok(()); }
                if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
                    if self.room.captions.load(Ordering::Acquire) {
                        self.emit(0, "caption", json!({"text": text.trim(), "final": end}));
                    }
                    if end {
                        crate::trace::note_for(0, "played", json!({"text": text.trim(), "began_ms": crate::trace::clock(start)}));
                        let mut lines = self.room.lines.lock().unwrap();
                        lines.push_back((now, text.trim().to_owned()));
                        while lines.front().is_some_and(|(at, _)| at.elapsed() > KEEP) {
                            lines.pop_front();
                        }
                    } else {
                        *self.room.partial.lock().unwrap() = text.trim().to_owned();
                    }
                }
            }
            if end {
                began = None;
                self.room.partial.lock().unwrap().clear();
                self.room.finished.fetch_add(1, Ordering::AcqRel);
            }
        }
    }
    /// True when the Mac was playing sound at any time since `since`.
    pub(super) fn playing(&self, since: Instant) -> bool {
        self.mac_sound.load(Ordering::Acquire) && self.room.loud.lock().unwrap().is_some_and(|at| at + Duration::from_millis(300) >= since)
    }
    /// What the Mac played from `since` on, waiting a moment for the line in progress.
    pub(super) fn played(&self, since: Instant, wait: bool) -> String {
        if wait && self.room.feed.lock().unwrap().is_some() {
            let before = self.room.finished.load(Ordering::Acquire);
            self.room.flush.store(true, Ordering::Release);
            let deadline = Instant::now() + Duration::from_millis(600);
            while self.room.finished.load(Ordering::Acquire) == before && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(15));
            }
        }
        let lines = self.room.lines.lock().unwrap();
        let mut text: Vec<&str> = lines.iter().filter(|(at, _)| *at + LONGEST + PAUSE >= since).map(|(_, t)| t.as_str()).collect();
        let partial = self.room.partial.lock().unwrap().clone();
        text.push(&partial);
        text.join(" ")
    }
    /// Everything the Mac played in the last `seconds`, for the model.
    pub(super) fn transcript(&self, seconds: u64) -> String {
        let since = Instant::now().checked_sub(Duration::from_secs(seconds)).unwrap_or_else(Instant::now);
        let lines = self.room.lines.lock().unwrap();
        let mut text: Vec<String> = lines.iter().filter(|(at, _)| *at >= since).map(|(_, t)| t.clone()).collect();
        text.push(self.room.partial.lock().unwrap().clone());
        text.join(" ").trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_macs_own_sound_is_never_a_request() {
        let played = "and that's why the new chip is so much faster than anything before it";
        assert!(replayed("the new chip is so much faster", played));
        assert!(replayed("that's why the new chip", played));
        assert!(!replayed("open my email", played));
        assert!(!replayed("pause the video and open my email please", played), "Their own words pass");
        assert!(!replayed("the", played), "A lone short word is not enough");
        assert!(replayed("faster chip", played));
        assert!(!replayed("open chip", played));
    }
}

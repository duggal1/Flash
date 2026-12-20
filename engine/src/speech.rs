//! PCM-driven endpoint detector. Durations are measured in samples, not callback count.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Quiet,
    Start,
    Speech,
    End,
}
pub struct Detector {
    floor: f32,
    stationary: u32,
    baseline: f32,
    broadband_samples: u32,
    broadband_rms: f32,
    on: u32,
    off: u32,
    active: bool,
    duration: u32,
    /// Samples since the last one that was a voice.
    pub silent: u32,
    /// The quietest and the loudest it has been during this sentence.
    low: f32,
    peak: f32,
}
impl Default for Detector {
    fn default() -> Self {
        Self {
            floor: 0.00045,
            stationary: 0,
            baseline: 0.,
            broadband_samples: 0,
            broadband_rms: 0.,
            on: 0,
            off: 0,
            active: false,
            duration: 0,
            silent: 0,
            low: f32::MAX,
            peak: 0.,
        }
    }
}
impl Detector {
    /// The words stopped while the sound went on, so that sound is the room. It becomes the floor.
    pub fn settle(&mut self) {
        if self.low < f32::MAX { self.floor = self.floor.max(self.low * 1.25); }
        (self.on, self.off, self.duration, self.active, self.low, self.peak) = (0, 0, 0, false, f32::MAX, 0.);
    }
    pub fn feed(&mut self, x: &[f32], rate: u32, sensitivity: f32) -> (Edge, f32) {
        if rate == 0 || x.is_empty() {
            return (Edge::Quiet, 0.);
        }
        let mean = x.iter().sum::<f32>() / x.len() as f32;
        let rms = (x.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / x.len() as f32).sqrt();
        let level = (rms * 18.).sqrt().min(1.);
        // A steady background already present at capture start can exceed the initial floor.
        if (rms - self.baseline).abs() > self.baseline * 0.22 {
            self.stationary = 0;
            self.baseline = rms;
        } else {
            self.stationary = self.stationary.saturating_add(x.len() as u32);
            if self.stationary >= rate / 2 {
                self.floor = rms;
            }
        }
        // A changed noise level can otherwise require 500 ms to learn plus
        // 200 ms of trailing silence. A stable broadband floor has little
        // adjacent-sample correlation. Never shorten a normal speech tail.
        if rms > 0.00018 && x.len() >= 32 {
            let difference = x
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).powi(2))
                .sum::<f32>();
            let whiteness = difference / (2.0 * rms * rms * (x.len() - 1) as f32);
            if (0.65..=1.35).contains(&whiteness) {
                if (rms - self.broadband_rms).abs() > self.broadband_rms * 0.26 {
                    self.broadband_samples = 0;
                    self.broadband_rms = rms;
                }
                self.broadband_rms += (rms - self.broadband_rms) * 0.2;
                self.broadband_samples = self.broadband_samples.saturating_add(x.len() as u32);
                if self.broadband_samples >= rate / 7 {
                    self.floor = self.broadband_rms;
                }
            } else {
                self.broadband_samples = 0;
            }
        } else {
            self.broadband_samples = 0;
        }
        let factor = 3.8 - 2.25 * sensitivity.clamp(0., 1.);
        // Automatic gain lifts the room between words, so quiet is also judged against their own voice.
        if self.active { self.peak = rms.max(self.peak * 0.1f32.powf(x.len() as f32 / (rate as f32 * 8.))); }
        let threshold = (self.floor.max(0.00018) * if self.active { 1.3 } else { factor })
            .max(if self.active { self.peak * 0.12 } else { 0. });
        // Keep uncorrelated noise in the pre-roll. It cannot interrupt
        // playback on its own. A correlated onset still includes that audio.
        let voiced = rms > threshold && (self.active || self.broadband_samples == 0);
        self.silent = if voiced { 0 } else { self.silent.saturating_add(x.len() as u32) };
        let n = x.len() as u32;
        if !self.active {
            if !voiced {
                self.floor = 0.966 * self.floor + 0.034 * rms;
                self.on = 0;
                return (Edge::Quiet, level);
            }
            self.on += n;
            if self.on < rate / 24 {
                return (Edge::Quiet, level);
            }
            self.active = true;
            return (Edge::Start, level);
        }
        self.duration += n;
        self.low = self.low.min(rms);
        self.off = if voiced { 0 } else { self.off + n };
        let wait = rate * 35 / 100;
        if self.off >= wait || self.duration > rate * 45 {
            self.on = 0;
            self.off = 0;
            self.duration = 0;
            self.active = false;
            (self.low, self.peak) = (f32::MAX, 0.);
            return (Edge::End, level);
        }
        (Edge::Speech, level)
    }
}

/// What the voice reads: no markup, no addresses, one flowing line.
pub fn spoken(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_whitespace().take(400) {
        let word = if word.contains("://") { "the link" } else { word };
        let word = word.trim_matches(|c| matches!(c, '*' | '`' | '#' | '_' | '>' | '|'));
        if word.is_empty() || word == "-" {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speech_is_one_plain_line() {
        assert_eq!(spoken("**Done.**\n- Opened `Chrome`"), "Done. Opened Chrome");
        assert_eq!(spoken("See https://example.com/a?b=c now"), "See the link now");
        assert_eq!(spoken("It costs 3.50"), "It costs 3.50");
        assert_eq!(spoken(" \n "), "");
    }
}

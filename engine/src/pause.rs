// Finish short, clean utterances during the endpoint wait. A speculative result
// is private until End. If the speaker continues, replay the entire prefix once.
use super::*;

#[derive(Default)]
pub(super) struct Pause {
    pcm: Vec<f32>,
    pending: Option<String>,
    disabled: bool,
}

impl Pause {
    pub(super) fn clear(&mut self) {
        self.pcm.clear();
        self.pending = None;
        self.disabled = false;
    }

    pub(super) fn push(
        &mut self,
        input: &[f32],
        rate: i32,
        end: bool,
        quiet: u32,
        mut decode: impl FnMut(&[f32], bool) -> Result<Option<String>>,
    ) -> Result<Option<String>> {
        if self.pending.is_some() {
            if end {
                return Ok(self.pending.take());
            }
            if quiet > 0 && self.pcm.len() + input.len() <= rate as usize * 3 {
                self.pcm.extend_from_slice(input);
                return Ok(None);
            }
            self.pending = None;
            self.replay(&mut decode)?;
        }
        if self.disabled || end || self.pcm.len() + input.len() > rate as usize * 3 {
            self.disabled = true;
            return decode(input, end);
        }
        self.pcm.extend_from_slice(input);
        if quiet < rate as u32 / 8 {
            return decode(input, false);
        }
        // Match the normal 250ms endpoint, including the final block rounding.
        let remaining = (rate as usize / 4).saturating_sub(quiet as usize);
        let pad = remaining.div_ceil(input.len()) * input.len();
        let real = self.pcm.len();
        self.pcm.resize(real + pad, 0.);
        let result = decode(&self.pcm[real - input.len()..], true);
        self.pcm.truncate(real);
        let draft = result?;
        if let Some(text) = draft.filter(|s| !s.trim().is_empty() && !speech::unfinished(s)) {
            self.pending = Some(text);
            return Ok(None);
        }
        self.replay(&mut decode)?;
        Ok(None)
    }

    fn replay(
        &mut self,
        decode: &mut impl FnMut(&[f32], bool) -> Result<Option<String>>,
    ) -> Result<()> {
        self.disabled = true;
        for chunk in self.pcm.chunks(8192) {
            decode(chunk, false)?;
        }
        self.pcm.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_stays_private_and_resumed_speech_replays_every_sample_once() {
        let mut pause = Pause::default();
        let mut heard = vec![];
        let mut decoder = |pcm: &[f32], end: bool| {
            if end {
                heard.clear();
                return Ok(Some("open mail".to_owned()));
            }
            heard.extend_from_slice(pcm);
            Ok(None)
        };
        for (sample, quiet) in [(1., 0), (2., 2000), (3., 2500), (4., 0)] {
            assert_eq!(
                pause
                    .push(&[sample; 500], 16000, false, quiet, &mut decoder)
                    .unwrap(),
                None
            );
        }
        assert_eq!(
            heard,
            [vec![1.; 500], vec![2.; 500], vec![3.; 500], vec![4.; 500]].concat()
        );
        assert!(pause.disabled);
    }

    #[test]
    fn only_endpoint_releases_text_and_reset_discards_it() {
        let mut pause = Pause::default();
        for reset in [true, false] {
            let block = [0.; 512];
            pause.clear();
            assert_eq!(
                pause
                    .push(&block, 16000, false, 2048, |_, end| Ok(
                        end.then(|| "stop".into())
                    ))
                    .unwrap(),
                None
            );
            if reset {
                pause.clear();
            }
            let answer = pause.push(&block, 16000, true, 0, |_, _| Ok(None)).unwrap();
            assert_eq!(answer.as_deref(), (!reset).then_some("stop"));
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "Requires installed Moonshine Streaming Medium INT8 and the WAV command fixtures"]
fn compare_pause_with_normal_endpoint() {
    use std::{fs, path::PathBuf};
    let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let corpus = std::env::var_os("WAV")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.sdk/test-speech"));
    let mut ear = Ear::open(&root.join("listen")).unwrap();
    let normalize = |t: &str| {
        t.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    let mut total = 0;
    let mut correct = [0; 2];
    let mut mismatches = vec![];
    for line in fs::read_to_string(corpus.join("ref.txt")).unwrap().lines() {
        let (id, expected) = line.split_once('|').unwrap();
        let bytes = fs::read(corpus.join(format!("{id}.wav"))).unwrap();
        let start = bytes.windows(4).position(|x| x == b"data").unwrap() + 8;
        let len = u32::from_le_bytes(bytes[start - 4..start].try_into().unwrap()) as usize;
        let audio: Vec<_> = std::iter::repeat_n(0., 6400)
            .chain(
                bytes[start..start + len]
                    .chunks_exact(2)
                    .map(|x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32768.),
            )
            .chain(std::iter::repeat_n(0., 16000))
            .collect();
        let mut results = Vec::new();
        for early in [false, true] {
            let mut pause = Pause::default();
            let mut detector = Detector::default();
            let mut heard = String::new();
            let mut ring = VecDeque::new();
            for block in audio.chunks(512) {
                let edge = detector.feed(block, 16000, 0.7).0;
                if matches!(edge, Edge::Quiet | Edge::Start) {
                    ring.extend(block);
                    while ring.len() > 16000 / 3 {
                        ring.pop_front();
                    }
                    if edge == Edge::Quiet {
                        continue;
                    }
                }
                let input = if edge == Edge::Start {
                    ring.make_contiguous()
                } else {
                    block
                };
                let end = edge == Edge::End;
                let result = pause
                    .push(
                        input,
                        16000,
                        end,
                        if early { detector.clean_pause() } else { 0 },
                        |x, last| ear.push(x, 16000, last),
                    )
                    .unwrap();
                if let Some(text) = result {
                    detector.patient(speech::unfinished(&text));
                    if end {
                        heard = text;
                    }
                }
                if end {
                    break;
                }
            }
            results.push(normalize(&heard));
            correct[early as usize] += (normalize(&heard) == normalize(expected)) as u32;
        }
        println!("{id}: {results:?}");
        if results[0] != results[1] {
            mismatches.push(id.to_owned());
        }
        total += 1;
    }
    println!("exact normalized transcripts {correct:?} of {total}");
    assert!(total > 0 && mismatches.is_empty(), "{mismatches:?}");
}

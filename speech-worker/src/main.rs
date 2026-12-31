use ptts::{
    checkpoint::{Checkpoint, ResolveOptions},
    preprocess::Lang,
    synth::{DeviceKind, Quant, SpeechOptions},
};
use std::{
    error::Error,
    io::{self, Read, Write},
    path::PathBuf,
};

/// Sentences keep their melody and lose the gap after them. Pauses shrink to a short breath, and
/// nothing silent is left at the start or the end.
#[derive(Default)]
struct Flow {
    started: bool,
    part: Vec<f32>,
    held: Vec<f32>,
}
impl Flow {
    /// 10 ms at 24 kHz.
    const STEP: usize = 240;
    const BREATH: usize = 8 * Self::STEP;
    fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        self.part.extend_from_slice(samples);
        let whole = self.part.len() / Self::STEP * Self::STEP;
        for step in self.part[..whole].chunks(Self::STEP) {
            let loud = (step.iter().map(|x| x * x).sum::<f32>() / Self::STEP as f32).sqrt();
            if loud < 0.006 {
                self.held.extend_from_slice(step);
                continue;
            }
            if self.started {
                let gap = self.held.len();
                if gap > Self::BREATH {
                    // Keep the fading end of one word and the soft start of the next.
                    out.extend_from_slice(&self.held[..Self::BREATH / 2]);
                    out.extend_from_slice(&self.held[gap - Self::BREATH / 2..]);
                } else {
                    out.extend_from_slice(&self.held);
                }
            } else {
                let keep = self.held.len().min(2 * Self::STEP);
                out.extend_from_slice(&self.held[self.held.len() - keep..]);
            }
            self.held.clear();
            self.started = true;
            out.extend_from_slice(step);
        }
        self.part.drain(..whole);
    }
    /// The last word fades out, then the next sentence may follow at once.
    fn finish(&mut self, out: &mut Vec<f32>) {
        let keep = self.held.len().min(Self::BREATH);
        out.extend_from_slice(&self.held[..keep]);
        self.held.clear();
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Missing model directory")?,
    );
    unsafe {
        libc::alarm(60);
        // Someone is listening right now. Threads made from here on inherit this.
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0);
    }
    let checkpoint = Checkpoint::resolve(
        &dir,
        ResolveOptions {
            quant: Quant::Q80,
            weights: None,
        },
    )?;
    let model = checkpoint
        .builder(Lang::En)
        .device(DeviceKind::Cpu)
        .add_voice("Zoey", dir.join("NbpkqMVS3CJeq2j8.safetensors"))
        .add_voice("Harper", dir.join("4SZHfMpw-p46Ywgs.safetensors"))
        .add_voice("Juniper", dir.join("NIWIOv5vTi5eRMj8.safetensors"))
        .add_voice("Everly", dir.join("vjFyp2BcCyTlUmYb.safetensors"))
        .add_voice("Bryony", dir.join("gfP44RlHwr2kEwk7.safetensors"))
        .build()?;
    if model.sample_rate() != 24000 {
        return Err("Unexpected Phonon sample rate".into());
    }
    let voices = [
        model.session_default(&SpeechOptions::default().voice("Zoey"))?,
        model.session_default(&SpeechOptions::default().voice("Harper"))?,
        model.session_default(&SpeechOptions::default().voice("Juniper"))?,
        model.session_default(&SpeechOptions::default().voice("Everly"))?,
        model.session_default(&SpeechOptions::default().voice("Bryony"))?,
    ];
    let mut input = io::stdin().lock();
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut frame = Vec::with_capacity(6404);
    loop {
        out.write_all(&0i32.to_ne_bytes())?;
        out.flush()?;
        unsafe { libc::alarm(0) };
        let mut word = [0; 4];
        if let Err(e) = input.read_exact(&mut word) {
            if e.kind() == io::ErrorKind::UnexpectedEof {
                return Ok(());
            }
            return Err(e.into());
        }
        let size = u32::from_ne_bytes(word) as usize;
        if !(1..=65536).contains(&size) {
            return Err("Invalid text size".into());
        }
        input.read_exact(&mut word)?;
        let voice = voices
            .get(u32::from_ne_bytes(word) as usize)
            .ok_or("Invalid voice")?;
        let mut text = vec![0; size];
        input.read_exact(&mut text)?;
        unsafe { libc::alarm(30) };
        let mut flow = Flow::default();
        let mut ready = Vec::new();
        let mut stream = voice.stream(std::str::from_utf8(&text)?)?;
        'speech: loop {
            let chunk = stream.next().transpose()?;
            match &chunk {
                Some(samples) => flow.push(samples, &mut ready),
                None => flow.finish(&mut ready),
            }
            for samples in ready.chunks(1600) {
                frame.clear();
                frame.extend_from_slice(&(samples.len() as i32).to_ne_bytes());
                for sample in samples {
                    frame.extend_from_slice(&sample.to_ne_bytes());
                }
                out.write_all(&frame)?;
                out.flush()?;
                // Bound synthesis to playback and drop the stream immediately on cancellation.
                let mut ack = [0];
                input.read_exact(&mut ack)?;
                if ack[0] == 0 {
                    break 'speech;
                }
                unsafe { libc::alarm(30) };
            }
            ready.clear();
            if chunk.is_none() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Flow;
    #[test]
    fn pauses_shrink_and_every_word_survives() {
        let word = |n: usize| (0..n).map(|i| (i as f32 * 0.2).sin() * 0.3).collect::<Vec<_>>();
        let mut speech = vec![0.; 7200];
        speech.extend(word(4800));
        speech.extend(vec![0.; 12000]);
        speech.extend(word(4800));
        speech.extend(vec![0.; 1200]);
        speech.extend(word(2400));
        speech.extend(vec![0.; 16800]);
        for size in [1, 239, 1920, 60000] {
            let (mut flow, mut out) = (Flow::default(), Vec::new());
            speech.chunks(size).for_each(|c| flow.push(c, &mut out));
            flow.finish(&mut out);
            let loud = out.iter().filter(|x| x.abs() > 0.).count();
            let all = speech.iter().filter(|x| x.abs() > 0.).count();
            assert_eq!(loud, all, "Words are never cut");
            // 20 ms lead, 80 ms for the long pause, 50 ms kept as it was, 80 ms tail.
            assert_eq!(out.len(), 12000 + 480 + 1920 + 1200 + 1920);
        }
    }
}

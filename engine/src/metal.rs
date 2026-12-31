// A resident helper keeps inference off the desktop and callback threads.
use crate::{pipe::{nonblocking, Until}, Result};
use std::time::{Duration, Instant};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
};

pub(super) struct Worker(Child);

fn response(reader: &mut impl Read) -> std::io::Result<Option<String>> {
    let mut header = [0; 4];
    reader.read_exact(&mut header)?;
    let n = i32::from_ne_bytes(header);
    match n {
        0 => Ok(None),
        1..=8191 => {
            let mut bytes = vec![0; n as usize];
            reader.read_exact(&mut bytes)?;
            let text = String::from_utf8(bytes)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            if text.trim().is_empty() { return Ok(None); }
            Ok(Some(if text.len() == text.trim().len() { text } else { text.trim().to_owned() }))
        }
        _ => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Invalid decoder reply {n}"),
        )),
    }
}

fn send_frame(out: &mut impl Write, prefix: &[u8], data: &[u8]) -> std::io::Result<()> {
    use std::io::{ErrorKind, IoSlice};
    if data.is_empty() { return out.write_all(prefix); }
    let mut buffers = &mut [IoSlice::new(prefix), IoSlice::new(data)][..];
    while !buffers.is_empty() {
        match out.write_vectored(buffers) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(n) => IoSlice::advance_slices(&mut buffers, n),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

impl Worker {
    pub(super) fn spawn(binary: &str, paths: &[&Path]) -> Result<Self> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut path = exe.with_file_name(binary);
        if !path.is_file() && !exe.ends_with("Flash") {
            path = Path::new(env!("FLASH_SDK")).join(binary);
        }
        let mut command = Command::new(path);
        // Phonon benefits from a smaller pool on the M1. Leave explicit tuning alone.
        if binary == "FlashVoice" && std::env::var_os("RAYON_NUM_THREADS").is_none() {
            command.env("RAYON_NUM_THREADS", "4");
        }
        let mut worker = Self(
            command
                .args(paths)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Start {binary}: {e}"))?,
        );
        let input = worker.0.stdin.as_ref().ok_or("No decoder input")?;
        let output = worker.0.stdout.as_mut().ok_or("No decoder output")?;
        nonblocking(input).and_then(|_| nonblocking(output)).map_err(|e| e.to_string())?;
        if response(&mut Until(output, Instant::now() + Duration::from_secs(30)))
            .map_err(|e| format!("Load {binary}: {e}"))?
            .is_some()
        {
            return Err("Unexpected decoder greeting".into());
        }
        Ok(worker)
    }
    pub(super) fn speak(
        &mut self,
        text: &str,
        voice: usize,
        callback: &mut dyn FnMut(&[f32]) -> bool,
    ) -> Result<()> {
        if text.len() > 65536 || text.contains('\0') {
            return Err("Invalid speech input".into());
        }
        if !callback(&[]) {
            return Ok(());
        }
        let input = self.0.stdin.as_mut().ok_or("Voice input closed")?;
        let limit = Duration::from_secs(10);
        let mut input = Until(input, Instant::now() + limit);
        input
            .write_all(&(text.len() as u32).to_ne_bytes())
            .and_then(|_| input.write_all(&(voice as u32).to_ne_bytes()))
            .and_then(|_| input.write_all(text.as_bytes()))
            .map_err(|e| format!("Send text: {e}"))?;
        let output = self.0.stdout.as_mut().ok_or("Voice output closed")?;
        let mut bytes = [0u8; 6400];
        let mut samples = [0f32; 1600];
        loop {
            let mut output = Until(&mut *output, Instant::now() + limit);
            let mut header = [0; 4];
            output
                .read_exact(&mut header)
                .map_err(|e| format!("Voice header: {e}"))?;
            let n = match i32::from_ne_bytes(header) {
                0 => return Ok(()),
                n @ 1..=1600 => n as usize,
                _ => return Err("Invalid synthesis result".into()),
            };
            output
                .read_exact(&mut bytes[..4 * n])
                .map_err(|e| format!("Voice samples: {e}"))?;
            for (sample, raw) in samples.iter_mut().zip(bytes[..4 * n].chunks_exact(4)) {
                *sample = f32::from_ne_bytes(raw.try_into().unwrap());
                if !sample.is_finite() {
                    return Err("Nonfinite speech data".into());
                }
            }
            // Synthesis waits for each reply, so a cancelled phrase stops at once.
            let more = callback(&samples[..n]);
            input.1 = Instant::now() + limit;
            input
                .write_all(&[u8::from(more)])
                .map_err(|e| format!("Voice reply: {e}"))?;
        }
    }
    #[cfg(test)]
    pub(super) fn freeze(&self) {
        assert!(Command::new("/bin/kill").args(["-STOP", &self.0.id().to_string()]).status().unwrap().success());
    }
    #[cfg(test)]
    pub(super) fn terminate(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
    pub(super) fn reset(&mut self, lane: u32) -> Result<()> {
        self.frame(&[], 16000, (lane << 2) | 2).map(|_| ())
    }
    pub(super) fn push(
        &mut self,
        lane: u32,
        x: &[f32],
        rate: i32,
        end: bool,
    ) -> Result<Option<String>> {
        if !(8000..=96000).contains(&rate) {
            return Err("Invalid sample rate".into());
        }
        let mut remaining = x;
        while remaining.len() > 32768 {
            self.frame(&remaining[..32768], rate, lane << 2)?;
            remaining = &remaining[32768..];
        }
        self.frame(remaining, rate, (lane << 2) | end as u32)
    }
    fn frame(&mut self, x: &[f32], rate: i32, op: u32) -> Result<Option<String>> {
        let result = self.exchange(x, rate, op);
        if result.is_err() {
            // Both lanes share a byte stream. A late reply must never become
            // the next lane's transcript, even if it still owns the worker.
            self.0.stdin.take();
            self.0.stdout.take();
            let _ = self.0.kill();
        }
        result
    }
    fn exchange(&mut self, x: &[f32], rate: i32, op: u32) -> Result<Option<String>> {
        let stdin = self.0.stdin.as_mut().ok_or("Decoder input closed")?;
        let header = [x.len() as u32, rate as u32, op];
        // All bit patterns of plain f32 and u32 are initialized, with no padding.
        let bytes = unsafe {
            std::slice::from_raw_parts(x.as_ptr().cast::<u8>(), std::mem::size_of_val(x))
        };
        let prefix = unsafe { std::slice::from_raw_parts(header.as_ptr().cast::<u8>(), 12) };
        let deadline = Instant::now() + Duration::from_secs(3);
        send_frame(&mut Until(stdin, deadline), prefix, bytes).map_err(|e| format!("Send PCM: {e}"))?;
        response(&mut Until(self.0.stdout.as_mut().ok_or("Decoder output closed")?, deadline))
            .map_err(|e| format!("Read decoder: {e}"))
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        drop(self.0.stdout.take());
        // A stopped helper cannot handle EOF. Reap it before loading new weights.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_frame_closes_both_lanes_before_a_late_reply_can_escape() {
        let child = Command::new("/bin/sh")
            .args(["-c", r"printf '\377\377\377\377\001\000\000\000x'; exec /bin/cat"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut worker = Worker(child);
        nonblocking(worker.0.stdin.as_ref().unwrap()).unwrap();
        nonblocking(worker.0.stdout.as_ref().unwrap()).unwrap();
        assert!(worker.push(1, &[], 16000, true).unwrap_err().contains("Invalid decoder reply"));
        assert_eq!(worker.push(0, &[], 16000, true).unwrap_err(), "Decoder input closed");
    }

    #[test]
    fn bounded_frames_reject_truncation_and_invalid_utf8() {
        for n in [1, 2, 3, 127, 2048, 8191] {
            let mut data = (n as i32).to_ne_bytes().to_vec();
            data.resize(4 + n, b'x');
            for len in [0, 1, 2, 3, 4, n + 3] {
                assert!(response(&mut &data[..len]).is_err());
            }
            assert_eq!(response(&mut &data[..]).unwrap().unwrap().len(), n);
            data[4] = 255;
            assert!(response(&mut &data[..]).is_err());
        }
        for n in [i32::MIN, -1, 8192, i32::MAX] {
            assert!(response(&mut &n.to_ne_bytes()[..]).is_err());
        }
    }
}

use super::*;

#[test]
fn resumed_speech_replays_every_sample_only_once_and_never_dispatches_a_guess() {
    for rate in [8000, 16000, 44100, 48000, 96000] {
        for gap in EARLY_QUIET_MS..350 {
            let mut ep = Endpoint::default();
            let mut stream = Vec::<f32>::new();
            let mut finishes = 0;
            let mut decode = |x: &[f32], end: bool| {
                stream.extend(x);
                if !end {
                    return Ok(None);
                }
                finishes += 1;
                let samples = std::mem::take(&mut stream);
                if finishes == 1 {
                    assert_eq!(samples, [1., 2.]);
                } else {
                    assert_eq!(samples, [1., 2., 3., 4., 5.]);
                }
                Ok(Some(finishes.to_string()))
            };
            for (i, silence) in [0, EARLY_QUIET_MS, gap, 0].into_iter().enumerate() {
                assert_eq!(
                    ep.feed(
                        &[i as f32 + 1.],
                        rate,
                        rate as u32 * silence / 1000,
                        false,
                        true,
                        &mut decode
                    )
                    .unwrap(),
                    None
                );
            }
            assert_eq!(
                ep.feed(&[5.], rate, rate as u32, true, true, decode)
                    .unwrap()
                    .as_deref(),
                Some("2")
            );
            assert!(ep.replayed);
        }
    }
}

#[test]
fn protected_audio_always_finishes_normally() {
    for protected_at in 0..4 {
        let mut ep = Endpoint::default();
        let mut audio = vec![];
        for (i, silence) in [0, 16 * EARLY_QUIET_MS, 5000, 5600].into_iter().enumerate() {
            let result = ep
                .feed(
                    &[i as f32],
                    16000,
                    silence,
                    i == 3,
                    i < protected_at,
                    |data, end| {
                        audio.extend_from_slice(data);
                        Ok(end.then(|| std::mem::take(&mut audio).len().to_string()))
                    },
                )
                .unwrap();
            assert_eq!(result, (i == 3).then(|| "4".to_string()));
        }
    }
}

#[test]
#[ignore = "requires FLASH_CORPUS containing audio, contrast and the two answer keys"]
fn paired_endpoint_corpus() {
    let root = PathBuf::from(std::env::var_os("FLASH_CORPUS").unwrap());
    let mut ear =
        Ear::open(&PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap()).join("listen"))
            .unwrap();
    ear.push(&[0.; 5120], 16000, true).unwrap();
    for (folder, key) in [("audio", "commands.txt"), ("contrast", "contrast.txt")] {
        let words = std::fs::read_to_string(root.join(key)).unwrap();
        let mut files = std::fs::read_dir(root.join(folder))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "wav"))
            .collect::<Vec<_>>();
        files.sort();
        assert!(!files.is_empty());
        for (num, path) in files.iter().enumerate() {
            let file = path.file_stem().unwrap().to_str().unwrap();
            let index = file.split('-').nth(1).unwrap().parse::<usize>().unwrap() - 1;
            let expected = words.lines().nth(index).unwrap();
            let raw = std::fs::read(path).unwrap();
            let at = raw.windows(4).position(|x| x == b"data").unwrap() + 8;
            let len = u32::from_le_bytes(raw[at - 4..at].try_into().unwrap()) as usize;
            let pcm: Vec<f32> = std::iter::repeat_n(0., 8000)
                .chain(
                    raw[at..at + len]
                        .chunks_exact(2)
                        .map(|x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32768.),
                )
                .chain(std::iter::repeat_n(0., 16000))
                .collect();
            for overlap in [num % 2 == 0, num % 2 != 0] {
                let mut d = Detector::default();
                let mut ep = Endpoint::default();
                let mut active = false;
                let mut result = None;
                let start = Instant::now();
                for (i, block) in pcm.chunks(320).enumerate() {
                    let at = start + Duration::from_millis((i + 1) as u64 * 20);
                    thread::sleep(at.saturating_duration_since(Instant::now()));
                    let (edge, _) = d.feed(block, 16000, 0.7);
                    active |= edge == Edge::Start;
                    if !active {
                        continue;
                    }
                    let input = if edge == Edge::Start {
                        &pcm[(i + 1).saturating_sub(18) * 320..(i + 1) * 320]
                    } else {
                        block
                    };
                    let t = ep
                        .feed(
                            input,
                            16000,
                            d.silent,
                            edge == Edge::End,
                            overlap,
                            |x, end| ear.push(x, 16000, end),
                        )
                        .unwrap();
                    if edge == Edge::End {
                        let text = t.unwrap_or_default();
                        let norm = |s: &str| {
                            s.to_lowercase()
                                .split(|c: char| !c.is_alphanumeric())
                                .filter(|x| !x.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ")
                        };
                        let late = at.elapsed().as_micros();
                        eprintln!(
                            "PAIR {folder} {file} {overlap} {late} {} {} {} {text}",
                            norm(&text) == norm(expected),
                            ep.replayed,
                            ep.work.as_millis()
                        );
                        result = Some(text);
                        break;
                    }
                }
                assert!(result.is_some(), "missing endpoint {file}");
            }
        }
    }
}

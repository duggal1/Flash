//! Real speech: the pinned Phonon worker on this Mac. Needs FLASH_MODELS.
#![cfg(feature = "native")]
use flash_engine::{assets, voice::Voice};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Instant,
};

const REPLY: &str = "I opened Chrome, found the flights to Tokyo, and sorted them by price. The cheapest one leaves Friday at nine in the morning and costs four hundred and twelve dollars. Want me to book it, or keep looking?";

struct CpuLoad {
    stop: Arc<AtomicBool>,
    workers: Vec<thread::JoinHandle<()>>,
}

// Failed assertions must not leave all cores busy for subsequent measurements.
impl Drop for CpuLoad {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

/// Every core busy, the way it is while Flash looks, thinks and acts at once.
fn load(cores: usize) -> CpuLoad {
    let stop = Arc::new(AtomicBool::new(false));
    let workers = (0..cores)
        .map(|_| {
            let stop = stop.clone();
            thread::spawn(move || {
                let mut x = 1u64;
                while !stop.load(Ordering::Relaxed) {
                    x = std::hint::black_box(x.wrapping_mul(6364136223846793005).wrapping_add(1));
                }
            })
        })
        .collect();
    CpuLoad { stop, workers }
}

#[test]
#[ignore = "requires the pinned Phonon files in FLASH_MODELS"]
fn synthesis_outruns_playback_even_under_load() {
    let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let folder = assets::install(&root, "speak", |_, _, _| {}).unwrap();
    let mut voice = Voice::open(&folder).unwrap();
    voice.run("Ready.", 0, &mut |_| true).unwrap();
    for cores in [0, 4, 8] {
        let _load = load(cores);
        for _ in 0..2 {
            let started = Instant::now();
            let (mut first, mut samples, mut worst) = (None, 0usize, 0f64);
            voice
                .run(REPLY, 0, &mut |x| {
                    if !x.is_empty() {
                        let at = started.elapsed().as_secs_f64();
                        first.get_or_insert(at);
                        samples += x.len();
                        // How far synthesis fell behind a speaker that started with the first chunk.
                        worst = worst.max(at - first.unwrap() - (samples - x.len()) as f64 / 24000.);
                    }
                    true
                })
                .unwrap();
            let took = started.elapsed().as_secs_f64();
            println!(
                "load {cores}: first {:.0} ms, {:.2} s of speech in {:.2} s, speed x{:.1}, worst lag {:.0} ms",
                first.unwrap() * 1000.,
                samples as f64 / 24000.,
                took,
                samples as f64 / 24000. / took,
                worst * 1000.
            );
        }
    }
}

/// A speaker that plays 24 kHz in real time and notes every moment it ran dry mid-phrase.
struct Speaker {
    events: std::sync::mpsc::Sender<serde_json::Value>,
    /// (arrived, samples, loud) for every chunk.
    chunks: std::sync::Mutex<Vec<(Instant, usize, bool)>>,
    silenced: std::sync::Mutex<Option<Instant>>,
}
impl flash_engine::runtime::Host for Speaker {
    fn emit(&self, v: serde_json::Value) {
        let _ = self.events.send(v);
    }
    fn native(&self, command: serde_json::Value) -> flash_engine::Result<serde_json::Value> {
        if command["cmd"] == "silence" {
            *self.silenced.lock().unwrap() = Some(Instant::now());
            self.chunks.lock().unwrap().clear();
        }
        Ok(serde_json::json!(true))
    }
    fn pcm(&self, x: &[f32]) -> f64 {
        let mut chunks = self.chunks.lock().unwrap();
        let loud = x.iter().any(|s| s.abs() > 0.02);
        chunks.push((Instant::now(), x.len(), loud));
        let (mut end, now) = (chunks[0].0, Instant::now());
        for (at, n, _) in chunks.iter() {
            end = end.max(*at) + std::time::Duration::from_secs_f64(*n as f64 / 24000.);
        }
        end.saturating_duration_since(now).as_secs_f64()
    }
}
impl Speaker {
    /// Gaps where the speaker had nothing left before the next chunk came, longer than 1 ms.
    /// Each audible gap is (milliseconds, samples played before it). Waiting before silence is not one.
    fn gaps(&self) -> Vec<(f64, usize)> {
        let chunks = self.chunks.lock().unwrap();
        let mut gaps = vec![];
        let mut end = chunks[0].0;
        let mut before = 0;
        for (at, n, loud) in chunks.iter() {
            if *loud && *at > end + std::time::Duration::from_millis(1) {
                gaps.push(((*at - end).as_secs_f64() * 1000., before));
            }
            before += n;
            end = end.max(*at) + std::time::Duration::from_secs_f64(*n as f64 / 24000.);
        }
        gaps
    }
    fn samples(&self) -> usize {
        self.chunks.lock().unwrap().iter().map(|c| c.1).sum()
    }
}

const SAYS: [&str; 5] = [
    "On it.",
    "Chrome is open and I'm searching for flights to Tokyo now.",
    "Found a few. The cheapest is four hundred and twelve dollars, leaving Friday morning.",
    "I also opened Notes and wrote down the flight number for you, JL 61.",
    "That's everything. Want me to keep an eye on the price?",
];

fn sample_counts(root: &std::path::Path, phrases: &[&str]) -> Vec<usize> {
    let folder = assets::install(root, "speak", |_, _, _| {}).unwrap();
    let mut alone = Voice::open(&folder).unwrap();
    phrases
        .iter()
        .map(|s| {
            let mut n = 0;
            alone.run(s, 0, &mut |x| { n += x.len(); true }).unwrap();
            n
        })
        .collect()
}

/// Five replies in a row while every core is busy: every one is played in full, back to back,
/// without the speaker ever running dry in the middle. A stop then silences the rest at once.
#[test]
#[ignore = "requires the pinned Phonon files in FLASH_MODELS"]
fn every_sentence_is_spoken_in_full_without_gaps_under_load() {
    use flash_engine::runtime::Runtime;
    let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let expected = sample_counts(&root, &SAYS);
    let (tx, rx) = std::sync::mpsc::channel();
    let host = Arc::new(Speaker { events: tx, chunks: Default::default(), silenced: Default::default() });
    let app = Runtime::new(host.clone(), root);
    app.settings("zoey", 70, true).unwrap();
    app.start_voice("speak".into());
    loop {
        let e = rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap();
        if e["kind"] == "speak" && e["value"]["ready"] == true {
            break;
        }
    }
    let _load = load(8);
    let started = Instant::now();
    for s in SAYS {
        app.speak(1, s);
        thread::sleep(std::time::Duration::from_millis(150));
    }
    let total: usize = expected.iter().sum();
    while host.samples() < total && started.elapsed().as_secs() < 30 {
        thread::sleep(std::time::Duration::from_millis(20));
    }
    let first = host.chunks.lock().unwrap()[0].0 - started;
    let gaps = host.gaps();
    let starts: Vec<usize> = expected.iter().scan(0, |a, n| { let s = *a; *a += n; Some(s) }).collect();
    println!("first sound {:?}, {} of {} samples, gaps {:?}, sentences start at {:?}", first, host.samples(), total, gaps, starts);
    assert_eq!(host.samples(), total, "Every sentence is spoken to its last sample");
    // Inside a sentence the speaker never runs dry. Between two, with every core taken, a
    // pause stays under half a second.
    for (ms, at) in &gaps {
        assert!(starts.contains(at) && *ms < 500., "Gap of {ms:.0} ms after sample {at}: {gaps:?}");
    }
    while let Ok(e) = rx.try_recv() {
        assert_ne!(e["kind"], "audio", "{e}");
    }

    // A long reply, then a stop half a second in: the speaker is told at once and nothing more arrives.
    app.speak(1, REPLY);
    thread::sleep(std::time::Duration::from_millis(500));
    let asked = Instant::now();
    app.hush();
    let silenced = host.silenced.lock().unwrap().unwrap();
    thread::sleep(std::time::Duration::from_millis(400));
    println!("stop to silence {:?}", silenced - asked);
    assert!(silenced - asked < std::time::Duration::from_millis(5));
    assert_eq!(host.samples(), 0, "Nothing is queued after a stop");
}

#[test]
#[ignore = "local Phonon timing with a silent sample sink"]
fn bench_voice_output() {
    use flash_engine::runtime::Runtime;
    use std::time::Duration;

    let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let phrases: Vec<_> = std::iter::once("Ready.").chain(SAYS).collect();
    let expected = sample_counts(&root, &phrases);
    let (tx, rx) = std::sync::mpsc::channel();
    let host = Arc::new(Speaker {
        events: tx,
        chunks: Default::default(),
        silenced: Default::default(),
    });
    let app = Runtime::new(host.clone(), root);
    app.settings("zoey", 70, true).unwrap();
    app.start_voice("speak".into());
    loop {
        let e = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        if e["kind"] == "speak" && e["value"]["ready"] == true {
            break;
        }
    }
    let mut timings = Vec::new();
    for index in std::iter::once(0).chain((1..phrases.len()).cycle().take(10)) {
        host.chunks.lock().unwrap().clear();
        let start = Instant::now();
        app.speak(1, phrases[index]);
        while host.samples() < expected[index] {
            assert!(start.elapsed() < Duration::from_secs(8));
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(host.samples(), expected[index]);
        if index != 0 {
            let chunks = host.chunks.lock().unwrap();
            let first = chunks.iter().find(|c| c.2).unwrap().0;
            timings.push((first - start).as_micros());
        }
        assert!(host.gaps().is_empty(), "speech underrun {:?}", host.gaps());
    }
    timings.sort();
    println!("first non-silent buffer us {timings:?}");
}

#[test]
#[ignore = "requires both pinned Phonon voices and a silent sample sink"]
fn completion_uses_only_its_own_voice_and_never_plays_during_warmup() {
    use flash_engine::runtime::Runtime;
    use std::time::Duration;

    let root = PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let expected = sample_counts(&root, &["Done."])[0];
    let (tx, rx) = std::sync::mpsc::channel();
    let host = Arc::new(Speaker {
        events: tx,
        chunks: Default::default(),
        silenced: Default::default(),
    });
    let app = Runtime::new(host.clone(), root);
    let next = || rx.recv_timeout(Duration::from_secs(30)).unwrap();
    app.settings("zoey", 70, true).unwrap();
    app.start_voice("speak".into());
    loop {
        let event = next();
        assert_ne!(event["kind"], "audio", "{event}");
        if event["kind"] == "speak" && event["value"]["ready"] == true { break; }
    }
    assert_eq!(host.samples(), 0);
    for (voice, text, cached) in [
        ("zoey", "Done.", true),
        ("harper", "Done.", false),
        ("zoey", "Done with the first page.", false),
        ("zoey", "Done.", true),
    ] {
        app.hush();
        app.settings(voice, 70, true).unwrap();
        app.speak(1, text);
        let mut first = 0;
        loop {
            let event = next();
            assert_ne!(event["kind"], "audio", "{event}");
            if event["value"]["first_pcm_ms"].is_number() { first += 1; }
            if event["value"]["synthesis_ms"].is_number() {
                assert_eq!(event["value"]["cached"] == true, cached);
                break;
            }
        }
        assert_eq!(first, 1);
        assert!(host.chunks.lock().unwrap().iter().any(|chunk| chunk.2));
        if cached { assert_eq!(host.samples(), expected); }
    }
}

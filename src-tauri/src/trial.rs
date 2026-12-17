//! Test builds only. Hears each line of a file as if it had been spoken, on the real desktop,
//! and writes every step with its time next to that file. Nothing is approved automatically.
use super::*;
use std::{io::Write, time::{Duration, Instant}};

static LOG: OnceLock<(Mutex<File>, Instant)> = OnceLock::new();
/// Requests begun and not yet ended.
static RUNNING: Mutex<(usize, usize)> = Mutex::new((0, 0));
static CHANGED: Condvar = Condvar::new();

pub fn event(v: &Value) {
    let Some((file, began)) = LOG.get() else { return };
    let kind = v["kind"].as_str().unwrap_or_default();
    if matches!(kind, "level" | "partial") {
        return;
    }
    let _ = writeln!(file.lock().unwrap(), "{:>8} {v}", began.elapsed().as_millis());
    let mut running = RUNNING.lock().unwrap();
    match kind {
        "begin" => running.0 += 1,
        "end" | "error" | "drop" => running.1 += 1,
        _ => return,
    }
    CHANGED.notify_all();
}
/// Until every request begun so far has ended, and at least one has begun since `seen`.
fn wait(seen: usize, limit: u64) {
    let running = RUNNING.lock().unwrap();
    let _ = CHANGED.wait_timeout_while(running, Duration::from_secs(limit), |r| r.0 <= seen || r.1 < r.0).unwrap();
}
pub fn start(app: Arc<Runtime>) {
    let Some(path) = std::env::args().skip_while(|a| a != "--try").nth(1) else { return };
    let log = File::create(format!("{path}.log")).expect("log");
    let _ = LOG.set((Mutex::new(log), Instant::now()));
    std::thread::spawn(move || {
        let _ = app.microphone(false);
        std::thread::sleep(Duration::from_secs(6));
        // Everything Flash says is kept, exactly as the speaker got it.
        event(&call(json!({"cmd":"record","path":format!("{path}.wav")})).unwrap_or_default());
        event(&call(json!({"cmd":"permissions"})).unwrap_or_default());
        // "@3 words" is said 3 seconds later without waiting, beside what is running.
        // Any other line waits until everything has ended.
        for line in std::fs::read_to_string(&path).unwrap_or_default().lines().filter(|l| !l.trim().is_empty()) {
            let (line, beside) = match line.strip_prefix('@').and_then(|l| l.split_once(' ')) {
                Some((secs, rest)) => (rest, secs.parse::<f64>().ok()),
                None => (line, None),
            };
            if let Some(secs) = beside {
                std::thread::sleep(Duration::from_secs_f64(secs.clamp(0., 120.)));
            }
            let seen = RUNNING.lock().unwrap().0;
            event(&json!({"kind":"request","value":line}));
            let _ = app.hear(line);
            if beside.is_none() {
                wait(seen, 420);
                std::thread::sleep(Duration::from_millis(800));
            }
        }
        let seen = RUNNING.lock().unwrap().0;
        wait(seen.saturating_sub(1), 420);
        // Let the last words play out before closing the recording.
        std::thread::sleep(Duration::from_secs(5));
        let _ = call(json!({"cmd":"record","path":""}));
        event(&json!({"kind":"finished"}));
        std::process::exit(0);
    });
}

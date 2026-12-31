//! Whole jobs on a real, hidden Chrome with the real planner, scored by what the site recorded.
//! Usage: FLASH_SHELL=tests/cases/shell web tests/web/jobs.json [name part]
use flash_engine::{runtime::{Host, Runtime}, Result};
use serde_json::{json, Value};
use std::{io::{BufRead, BufReader, Write}, process::{Child, ChildStdin, Command, Stdio}, sync::{mpsc, Arc, Mutex}, time::{Duration, Instant}, collections::{HashMap, HashSet}};
type Waiting = Arc<Mutex<HashMap<u64, mpsc::Sender<Value>>>>;
struct Web { send: Mutex<(Option<ChildStdin>, u64)>, waiting: Waiting, events: Mutex<mpsc::Sender<Value>>, calls: Mutex<Vec<String>>, child: Mutex<Child> }
impl Web {
    fn new(events: mpsc::Sender<Value>) -> Arc<Self> {
        let node = std::env::var("FLASH_NODE").unwrap_or("node".into());
        let mut child = Command::new(node).arg("tests/web/host.mjs").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        assert!(lines.next().unwrap().unwrap().contains("ready"));
        let waiting = Waiting::default();
        let shared = waiting.clone();
        std::thread::spawn(move || for line in lines.map_while(std::result::Result::ok) {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if let Some(tx) = shared.lock().unwrap().remove(&v["n"].as_u64().unwrap_or(0)) { let _ = tx.send(v); }
        });
        Arc::new(Self { send: Mutex::new((child.stdin.take(), 0)), waiting, events: Mutex::new(events), calls: Mutex::default(), child: Mutex::new(child) })
    }
    fn ask(&self, mut c: Value) -> Result<Value> {
        let (tx, rx) = mpsc::channel();
        {
            let mut to = self.send.lock().unwrap();
            to.1 += 1;
            c["n"] = json!(to.1);
            self.waiting.lock().unwrap().insert(to.1, tx);
            writeln!(to.0.as_mut().ok_or("closed")?, "{c}").map_err(|e| e.to_string())?;
        }
        let v = rx.recv_timeout(Duration::from_secs(20)).map_err(|_| "the test browser did not answer")?;
        match v["failure"].as_str() { Some(why) => Err(why.into()), None => Ok(v["ok"].clone()) }
    }
}
impl Host for Web {
    fn emit(&self, v: Value) { let _ = self.events.lock().unwrap().send(v); }
    fn native(&self, c: Value) -> Result<Value> {
        let out = self.ask(c.clone());
        if let Err(why) = &out { self.calls.lock().unwrap().push(format!("{} {} -> {why}", c["cmd"], c["verb"])); }
        out
    }
    fn pcm(&self, _: &[f32]) -> f64 { 0. }
}
mod support;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let jobs: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let only = args.get(2).cloned().unwrap_or_default();
    let root = std::env::temp_dir().join(format!("flash-web-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("memory.txt"), "").unwrap();
    support::isolate(&root);
    let (tx, rx) = mpsc::channel();
    let web = Web::new(tx);
    let app = Runtime::new(web.clone(), root.clone());
    app.configure(std::env::var("FLASH_PLANNER").unwrap_or_else(|_| app.planner().into()), "Be concise and direct.".into(), false).unwrap();
    app.warm();
    support::check_warmup(|wait| rx.recv_timeout(wait));
    // Exercises the real speech worker with a silent output. Never open a device.
    let narrate = std::env::var_os("FLASH_WEB_NARRATION").is_some();
    if narrate {
        let models = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
        std::os::unix::fs::symlink(models.canonicalize().unwrap().join("speak"), root.join("speak")).unwrap();
        app.settings("zoey", 70, true).unwrap();
        app.start_voice("speak".into());
        loop {
            let event = rx.recv_timeout(Duration::from_secs(60)).expect("speaker warmup");
            if event["kind"] == "speak" && event["value"]["ready"] == true { break; }
            assert_ne!(event["kind"], "audio", "{event}");
        }
    }
    let mut limited = false;
    let (mut passed, mut total, mut times) = (0, 0, vec![]);
    let spacing = Duration::from_millis(std::env::var("FLASH_CASE_INTERVAL_MS").ok()
        .map(|s| s.parse::<u64>().expect("invalid case interval")).unwrap_or(0));
    let mut next = Instant::now();
    for job in jobs.iter().filter(|j| j["name"].as_str().unwrap().contains(&only) && args.get(3).is_none_or(|_| j["name"] == only.as_str())) {
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        web.ask(json!({"cmd":"start","workspace":job["workspace"],"tabs":job["tabs"].as_array().map_or(0, Vec::len),"url":job["start"].as_str().unwrap_or("https://www.google.com/")})).unwrap();
        std::thread::sleep(Duration::from_millis(900));
        while rx.try_recv().is_ok() {}
        web.calls.lock().unwrap().clear();
        // The pretend Mac's open tabs, clipboard and command log start fresh for each job.
        for f in [".commands", ".clipboard"] { let _ = std::fs::remove_file(root.join(f)); }
        let tabs: Vec<String> = job["tabs"].as_array().into_iter().flatten().enumerate()
            .map(|(i, t)| format!("Google Chrome\t1\t{}\t{}\t{}\t101\t{}", i + 1, t[0].as_str().unwrap(), t[1].as_str().unwrap(), i + 1)).collect();
        std::fs::write(root.join(".tabs"), tabs.join("\n")).unwrap();
        // Sound jobs: a real microphone path with the recogniser, and a hand that snaps every two
        // seconds until the sound is learned, then once more.
        let learned = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let snapping = job["snap"].as_bool() == Some(true);
        if snapping {
            let models = std::path::PathBuf::from(std::env::var("HOME").unwrap()).join("Library/Application Support/studio.flash.desktop/Models-v1");
            for name in ["listen", "speak"] { let _ = std::os::unix::fs::symlink(models.join(name), root.join(name)); }
            app.start_voice("listen".into());
            while rx.recv_timeout(Duration::from_secs(90)).expect("the recogniser never got ready")["value"]["ready"] != true {}
            app.microphone(true).unwrap();
            let (app, learned) = (app.clone(), learned.clone());
            std::thread::spawn(move || {
                let mut after = 0;
                for seed in 1..40u64 {
                    if learned.load(std::sync::atomic::Ordering::Acquire) { after += 1; }
                    if after > 1 { break; }
                    for block in snap(seed).chunks(512) { app.audio(block, 48_000); std::thread::sleep(Duration::from_micros(10_667)); }
                    std::thread::sleep(Duration::from_millis(1500));
                }
            });
        }
        let mut update = false;
        let mut report = false;
        let mut audio_errors = vec![];
        let began = Instant::now();
        let mut activity = vec![];
        for (i, said) in job["say"].as_array().unwrap().iter().enumerate() {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(job["gap"].as_u64().unwrap_or(200)));
                if job["during_scroll"] == true { web.ask(json!({"cmd":"mark"})).unwrap(); }
            }
            app.hear(said.as_str().unwrap()).unwrap();
        }
        let (mut open, mut any, mut spoken, mut steps, mut ends, mut replies, mut first) = (HashSet::new(), false, vec![], vec![], vec![], 0, None);
        loop {
            let wait = if any && open.is_empty() { Duration::from_millis(job["settle"].as_u64().unwrap_or(700)) } else { Duration::from_secs(if job["during_scroll"] == true { job["observe_seconds"].as_u64().unwrap_or(30) } else { job["within"].as_u64().unwrap_or(0).max(90) }).saturating_sub(began.elapsed()) };
            let Ok(e) = rx.recv_timeout(wait) else { break };
            let (id, value) = (e["id"].as_u64().unwrap_or(0), e["value"].as_str().unwrap_or_default().to_owned());
            if matches!(e["kind"].as_str(), Some("begin"|"step"|"delta"|"error"|"end"|"drop"|"review"|"timing")) {
                activity.push(json!({"ms":began.elapsed().as_millis(),"event":e}));
            }
            match e["kind"].as_str().unwrap_or_default() {
                "begin" => { any = true; open.insert(id); }
                "delta" => spoken.push(value),
                "audio" if narrate => audio_errors.push(value),
                "timing" if narrate && e["value"]["first_pcm_ms"].is_number() => {
                    let progress = e["value"]["progress"] == true;
                    println!("non-silent PCM after {} ms, progress {}, job active {}", e["value"]["first_pcm_ms"], progress, open.contains(&id));
                    update |= progress && open.contains(&id);
                    report |= !progress && id != 0;
                }
                "step" if value.contains("learned the sound") => { learned.store(true, std::sync::atomic::Ordering::Release); steps.push(format!("{:>5} [{id}] {value}", began.elapsed().as_millis())); }
                "step" => { first.get_or_insert(began.elapsed()); steps.push(format!("{:>5} [{id}] {value}", began.elapsed().as_millis())); }
                "timing" if e["value"]["reply_ms"].is_number() => {
                    println!("planner {} ms", e["value"]["first_ms"]);
                    replies += 1;
                }
                "review" => { steps.push(format!("ASKED {}", e["value"]["preview"])); app.hear("no").unwrap(); }
                k @ ("end" | "error" | "drop") => { open.remove(&id); ends.push(format!("{k} {value}")); }
                _ => {}
            }
        }
        let took = if any && open.is_empty() {
            activity.last().and_then(|a| a["ms"].as_f64()).unwrap_or_default() / 1000.
        } else { began.elapsed().as_secs_f64() };
        next = began + spacing * replies.max(1);
        app.stop(None);
        if ends.iter().any(|e: &String| e.contains("hit your") && e.contains("limit") || e.contains("Codex limit:")) {
            eprintln!("Out of planner quota: {ends:?}");
            limited = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
        let state = web.ask(json!({"cmd":"state"})).unwrap();
        // Every `want` must be there once the job ended, once only, and nothing from `never`.
        let logs: Vec<String> = state["logs"].as_array().into_iter().flatten().filter_map(Value::as_array).flatten().filter_map(|l| l.as_str().map(str::to_lowercase)).collect();
        let words = spoken.concat().to_lowercase();
        let pages = state["all"].to_string().to_lowercase();
        let list = |k: &str| job[k].as_array().into_iter().flatten().map(|v| v.as_str().unwrap().to_lowercase()).collect::<Vec<_>>();
        let mut wrong: Vec<String> = audio_errors;
        if narrate && !update { wrong.push("no progress audio while working".into()); }
        if narrate && !report { wrong.push("no report audio".into()); }
        if let Some(expected) = job["selection"].as_object() {
            let saved = &state["records"][0];
            if state["records"].as_array().map(Vec::len) != Some(1) || saved["chosen"].as_object() != Some(expected) {
                wrong.push(format!("incorrect saved record: {}", state["records"]));
            }
            let text = saved["text"].as_str().unwrap_or_default().to_lowercase();
            for rule in list("content") {
                let missing = rule.trim_start_matches('!').split('|').all(|word| !text.contains(word));
                if missing != rule.starts_with('!') { wrong.push(format!("saved text failed {rule:?}: {text}")); }
            }
            if ends.is_empty() || ends.iter().any(|e| !e.starts_with("end ") || e == "end Not finished" || e == "end Stopped") {
                wrong.push("unfinished request".into());
            }
        }
        for w in list("want") { match { let (head, rest) = w.split_once('*').unwrap_or((&w, "")); logs.iter().filter(|l| l.starts_with(head) && l.contains(rest)).count() } { n if n as u64 == job["times"][w.as_str()].as_u64().unwrap_or(1) => {} n => wrong.push(format!("{w:?} happened {n} times")) } }
        for w in list("never") { if logs.iter().any(|l| l.starts_with(&w)) { wrong.push(format!("{w:?} must not happen")); } }
        for w in list("told") { if !w.split('|').any(|w| words.contains(w)) { wrong.push(format!("did not say {w:?}")); } }
        let ran = std::fs::read_to_string(root.join(".commands")).unwrap_or_default().to_lowercase();
        for w in list("ran") { if !w.split('|').any(|w| ran.contains(w)) { wrong.push(format!("never ran {w:?}")); } }
        for w in list("pages") { if !w.split('|').any(|w| pages.contains(w)) { wrong.push(format!("{w:?} is not open")); } }
        if let Some(n) = job["windows"].as_u64() { if state["layout"].as_array().map_or(0, Vec::len) as u64 != n { wrong.push(format!("{} windows side by side, not {n}", state["layout"].as_array().map_or(0, Vec::len))); } }
        // Pages Flash opened and left behind count against it.
        if let Some(most) = job["most_tabs"].as_u64() { if state["tabs"].as_u64().unwrap_or(0) > most { wrong.push(format!("{} tabs are open, {most} would do", state["tabs"])); } }
        if job["during_scroll"] == true {
            if let Some(minimum) = job["scroll_seconds"].as_f64() {
                let stats = &state["scrollStats"];
                let span = (stats["last"].as_f64().unwrap_or_default() - stats["first"].as_f64().unwrap_or_default()) / 1000.;
                println!("{} DOM scroll events over {span:.2}s", stats["count"]);
                if span < minimum { wrong.push(format!("scroll lasted less than {minimum}s")); }
                if !open.is_empty() { wrong.push("scroll failed to finish".into()); }
            }
            if state["savedVisible"] != true { wrong.push("did not save a post in view at speech".into()); }
            if state["resumed"] != true { wrong.push("scroll did not resume after saving".into()); }
        }
        if job["closed"] == true && state["tabsLeft"] != 0 && std::fs::read_to_string(root.join(".tabs")).is_ok_and(|t| tabs.iter().any(|l| t.contains(l.as_str()))) { wrong.push("original tabs still open".into()); }
        if !open.is_empty() && !(job["during_scroll"] == true && state["resumed"] == true) { wrong.push("never ended".into()); }
        if ends.iter().any(|e| e.starts_with("error")) { wrong.push("ended in an error".into()); }
        let most = job["within"].as_f64().unwrap_or(20.);
        // A long scroll goes on past the end of its job.
        if took > most && job["during_scroll"] != true { wrong.push(format!("took longer than {most} seconds")); }
        let normalized = words.replace('’', "'");
        if ["couldn't", "can't", "cannot", "unable"].iter().any(|w| normalized.contains(w)) { wrong.push("said it could not".into()); }
        let count = spoken.concat().split_whitespace().count();
        if job["acceptance"] == true {
            if ends.is_empty() || ends.iter().any(|e| !e.starts_with("end ") || e == "end Not finished" || e == "end Stopped") {
                wrong.push("task did not complete".into());
            }
            if let Some(expected) = job["expected"].as_array() {
                if state["records"].as_array()!=Some(expected) { wrong.push("saved workflow differs from expected records".into()); }
            }
            println!("METRICS {}",json!({"name":job["name"],"events":activity,"elapsed":took,"open":open,"errors":wrong,"state":state,"speech":spoken,"ends":ends,"replies":replies,"refused":web.calls.lock().unwrap().clone()}));
        }
        total += 1; passed += wrong.is_empty() as usize; times.push(took);
        println!("{} {} {took:.1}s {replies} replies, {count} words: {}\n     did {logs:?} {ends:?}", if wrong.is_empty() { "PASS" } else { "FAIL" }, job["name"].as_str().unwrap(), spoken.concat().trim());
        if !wrong.is_empty() || std::env::var_os("FLASH_STEPS").is_some() { println!("     wrong: {wrong:?}\n     {}\n     refused: {:?}", steps.join("\n     "), web.calls.lock().unwrap()); }
    }
    times.sort_by(f64::total_cmp);
    let label = if jobs.iter().any(|j| j["workspace"].is_object()) { "browser subchecks" } else { "whole jobs" };
    println!("\n{passed} of {total} {label} done, median {:.1}s", times.get(times.len() / 2).unwrap_or(&0.));
    // Closing its input lets it close Chrome and remove the profile.
    drop(app);
    web.send.lock().unwrap().0 = None;
    let _ = web.child.lock().unwrap().wait();
    let _ = std::fs::remove_dir_all(&root);
    if limited { std::process::exit(2); }
    if total == 0 || passed != total { std::process::exit(1); }
}

/// Half a second at 48 kHz with one finger snap in a quiet room: a bright crack gone in 10 ms.
fn snap(seed: u64) -> Vec<f32> {
    let (mut s, mut prev) = (seed.wrapping_mul(0x9e3779b97f4a7c15) | 1, 0.);
    let mut noise = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s % 20_001) as f32 / 10_000. - 1. };
    let mut x: Vec<f32> = (0..8000).map(|_| noise() * 0.002).collect();
    for i in 0..2400 { let v = noise(); x[2000 + i] += (v - prev) * 0.5 * (-(i as f32) / 70.).exp(); prev = v; }
    x.iter().flat_map(|v| [*v; 3]).collect()
}

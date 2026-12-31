#![cfg(feature = "native")]
//! Steps written before their screen exists. `gather` reads a whole feed without a model call, `press NAME near WORDS` finds its own post
//! again, and nothing counts as done unless the screen showed it. It sets HOME, so it is alone.
use flash_engine::{runtime::{Host, Runtime}, Result};
use serde_json::{json, Value};
use std::{fs, os::unix::fs::PermissionsExt, sync::{mpsc, Arc, Mutex}, time::{Duration, Instant}};

const CLAUDE: &str = r#"#!/usr/bin/python3
import sys, json, time
def send(o): sys.stdout.write(json.dumps(o) + "\n"); sys.stdout.flush()
for raw in sys.stdin:
    m = json.loads(raw)
    if m["type"] == "control_request": continue
    said = m["message"]["content"][-1]["text"]; head = said.split("\n")[0]
    with open(sys.argv[0] + ".log", "a") as log: log.write(json.dumps(said) + "\n")
    if "Rehearsal" in said: reply = "done"
    elif "best art" in head:
        # It thinks for a while. The page must already be on its way.
        if "New request" in head: time.sleep(0.2); reply = "open https://x.com/home\ngather 7\npress Wrong"
        else: reply = "press Bookmark near Storm over the sea\nsay I saved the storm.\ndone"
    elif "wander" in head:
        # A scroll in the middle of the work. It used to end the whole request there.
        if "New request" in head: reply = "say Having a look.\ngather 1"
        elif "wheel: scrolled" in said: reply = "press Bookmark near Post 2\nsay I saved it.\ndone"
        else: reply = "wheel -8"
    elif "read once" in head:
        reply = "talk Storm over the sea.\ngather 1" if "New request" in head else "talk Storm over the sea.\ndone"
    elif "lazy" in head: reply = "gather 2" if "New request" in head else "say Should I save that one?\ndone"
    elif "liar" in head: reply = "say I saved it.\ndone"
    elif "timeout after saving" in head:
        if "New request" in head: reply = "press Bookmark near Post 1\npress Bookmark near Post 1\ndone"
        elif "AXPress uncertain." in said and "Bookmarked" in said: reply = "say The bookmark is there.\ndone"
        else: reply = "stuck Unexpected retry"
    elif "stubborn" in head: reply = "press Bookmark near Post 1\nsay I saved it.\ndone"
    elif "vague" in head: reply = "press first video\nsay Playing it.\ndone" if "New request" in head else "say I can't tell.\ndone"
    else: reply = "done"
    send({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": reply}}})
    send({"type": "result", "is_error": False})
"#;

#[derive(Default)]
struct Feed { open: bool, top: i64, saved: Vec<usize>, reads: u64, dead: bool, uncertain: bool, posts: Vec<(Instant, String)> }
struct Desk(Mutex<Feed>, Mutex<mpsc::Sender<Value>>);
const WORDS: [&str; 10] = ["Post 0", "Post 1", "Post 2", "Post 3", "Post 4", "Storm over the sea", "Post 6", "Post 7", "Post 8", "Post 9"];
impl Host for Desk {
    fn pcm(&self, _: &[f32]) -> f64 { 0. }
    fn emit(&self, v: Value) { let _ = self.1.lock().unwrap().send(v); }
    fn native(&self, c: Value) -> Result<Value> {
        let mut f = self.0.lock().unwrap();
        Ok(match c["cmd"].as_str().unwrap() {
            "read" => {
                f.reads += 1;
                let n = f.reads;
                let (mut items, mut controls) = (vec![], vec![]);
                for (i, words) in WORDS.iter().enumerate().filter(|_| f.open) {
                    let y = 100 + i as i64 * 300 - f.top;
                    if (0..700).contains(&y) { items.push(format!("text \"{words}\" 400 {y}")); }
                    if (0..700).contains(&(y + 60)) {
                        for (k, label) in ["Like", if f.saved.contains(&i) { "Bookmarked" } else { "Bookmark" }].iter().enumerate() {
                            let x = 300 + 200 * k as i64;
                            items.push(format!("button \"{label}\" {x} {}", y + 60));
                            controls.push(json!({"key":format!("{i} {label} {n}"),"role":"AXButton","label":label,"x":x,"y":y + 60}));
                        }
                    }
                }
                json!({"pid":1,"window":if f.open { 3 } else { 2 },"app":if f.open {"Google Chrome"} else {"Finder"},"title":if f.open {"Home / X"} else {"Desktop"},"time":"","complete":true,
                    "motion":{"major":0,"tick":n},"items":items,"controls":controls})
            }
            "scroll_here" => {
                assert_eq!(c["expected"], json!([1, 3]), "scrolled before the page was there");
                f.top = (f.top - c["lines"].as_i64().unwrap() * 40).clamp(0, 2400);
                json!({"sent":true})
            }
            "press" => {
                let key: Vec<&str> = c["key"].as_str().unwrap().split(' ').collect();
                if key[2].parse::<u64>().unwrap() != f.reads { return Err("stale".into()); }
                let at = key[0].parse().unwrap();
                if !f.dead && key[1] == "Bookmark" { f.saved.push(at); }
                f.posts.push((Instant::now(), format!("press {} {at}", key[1])));
                if f.uncertain { return Err("AXPress uncertain. Inspect the result.".into()); }
                json!({})
            }
            "act" => {
                assert_eq!(c["verb"], "open");
                f.posts.push((Instant::now(), format!("open {}", c["text"].as_str().unwrap())));
                f.open = true;
                json!({"note":"in front","pid":1,"window":3})
            }
            "front_window" => json!([1, if f.open { 3 } else { 2 }]),
            "motion" => json!({"major":0,"tick":0}),
            "reaction" => json!({"changed":true}),
            "spot" | "permissions" => json!({}),
            _ => json!(true),
        })
    }
}

#[test]
fn steps_run_ahead_of_the_screen_and_only_a_seen_result_is_done() {
    let home = std::env::temp_dir().join(format!("flash-ahead-{}", std::process::id()));
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("claude"), CLAUDE).unwrap();
    fs::set_permissions(bin.join("claude"), fs::Permissions::from_mode(0o755)).unwrap();
    std::env::set_var("HOME", &home);
    let (tx, rx) = mpsc::channel();
    let desk = Arc::new(Desk(Mutex::default(), Mutex::new(tx)));
    let app = Runtime::new(desk.clone(), home.clone());
    app.configure("haiku".into(), "Brief.".into(), false).unwrap();
    app.warm();
    while rx.recv_timeout(Duration::from_secs(10)).unwrap()["kind"] != "brain" {}
    let run = |words: &str, feed: Feed| {
        *desk.0.lock().unwrap() = feed;
        let began = Instant::now();
        app.hear(words).unwrap();
        let mut said = String::new();
        loop {
            let e = rx.recv_timeout(Duration::from_secs(10)).expect(words);
            if e["kind"] == "delta" { said += e["value"].as_str().unwrap(); }
            if let Some(kind @ ("end" | "error")) = e["kind"].as_str() {
                let f = desk.0.lock().unwrap();
                let did: Vec<String> = f.posts.iter().map(|p| p.1.clone()).collect();
                let first = f.posts.first().map(|p| p.0.duration_since(began));
                return (did, said.trim().to_owned(), format!("{kind} {}", e["value"].as_str().unwrap()), f.saved.clone(), first, began.elapsed());
            }
        }
    };
    // The page opens at once, once. The post is three screens down, and gets saved, not its neighbour.
    let (did, said, end, saved, _, whole) = run("Open Twitter, find the best art post and save it", Feed::default());
    assert_eq!(did, ["open https://x.com/home", "press Bookmark 5"]);
    assert_eq!((said.as_str(), end.as_str(), saved), ("I saved the storm.", "end Done", vec![5]));
    let log = fs::read_to_string(bin.join("claude.log")).unwrap();
    let asked: Vec<String> = log.lines().map(|l| serde_json::from_str(l).unwrap()).filter(|t: &String| t.contains("best art")).collect();
    assert_eq!(asked.len(), 2, "one plan, one choice");
    assert!(asked[1].contains("- Storm over the sea") && asked[1].contains("Screen 7"), "{}", asked[1]);
    println!("open, read seven screens, choose, go back and save: {whole:?}, two model replies");

    let ready = || Feed { open: true, ..Feed::default() };
    // A verification turn must not replay the report. A new request may ask for it again.
    for _ in 0..2 {
        let (_, said, end, ..) = run("read once", ready());
        assert_eq!((said.as_str(), end.as_str()), ("Storm over the sea.", "end Done"));
    }
    // Words come first, and a scroll halfway does not end the request.
    let (did, said, end, saved, ..) = run("wander down and save the second one", ready());
    assert_eq!((did, end.as_str(), saved), (vec!["press Bookmark 2".to_owned()], "end Done", vec![2]));
    assert!(said.starts_with("Having a look.") && said.ends_with("I saved it."), "{said}");
    // A late AX reply must stop the rest of this batch. The next look proves the result.
    let (did, said, end, saved, ..) = run("timeout after saving", Feed { uncertain: true, ..ready() });
    assert_eq!((did, said.as_str(), end.as_str(), saved), (vec!["press Bookmark 1".to_owned()], "The bookmark is there.", "end Done", vec![1]));
    // The button did nothing. No words about success, and it is not pressed again.
    let (did, said, end, ..) = run("find the stubborn one and save it", Feed { dead: true, ..ready() });
    assert_eq!((did.len(), said.as_str()), (1, ""), "{did:?}");
    assert!(end.starts_with("error"), "{end}");
    // Already saved: nothing is pressed, which would undo it.
    let (did, said, end, ..) = run("find the stubborn one and save it", Feed { saved: vec![1], ..ready() });
    assert_eq!((did.len(), said.as_str(), end.as_str()), (0, "I saved it.", "end Done"));
    // A description is not a name. It looks down the page for it, presses nothing, and goes back up.
    let (did, .., took) = run("read the vague one", ready());
    assert!(did.is_empty() && took < Duration::from_millis(4000), "{did:?} {took:?}");
    assert_eq!(desk.0.lock().unwrap().top, 0, "left where they were reading");
    let prompts = fs::read_to_string(bin.join("claude.log")).unwrap();
    let first = prompts.lines().filter_map(|line| serde_json::from_str::<String>(line).ok())
        .find(|text| text.starts_with("New request") && text.lines().next().unwrap().contains("read the vague one")).unwrap();
    assert!(first.contains("Bookmark") && !first.contains("gather 4"), "A short, populated page needs no loading hint");
    fs::remove_dir_all(home).unwrap();
}

#[test]
#[ignore = "requires local Phonon, isolated planner, no desktop"]
fn narration_never_holds_the_hands() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Condvar;
    struct SlowSpeaker {
        desk: Desk,
        attempts: AtomicUsize,
        release: (Mutex<bool>, Condvar),
    }
    impl Host for SlowSpeaker {
        fn emit(&self, v: Value) { self.desk.emit(v); }
        fn native(&self, cmd: Value) -> Result<Value> { self.desk.native(cmd) }
        fn pcm(&self, data: &[f32]) -> f64 {
            assert!(!data.is_empty());
            match self.attempts.fetch_add(1,Ordering::SeqCst) {
                0 => -1., // Device is reopening. This buffer was not accepted.
                1 => {
                    self.desk.emit(json!({"kind":"waiting_for_device"}));
                    let (lock, signal) = &self.release;
                    let (released, timeout) = signal.wait_timeout_while(lock.lock().unwrap(),
                        Duration::from_secs(12), |v| !*v).unwrap();
                    assert!(*released && !timeout.timed_out());
                    0.
                }
                _ => 0.
            }
        }
    }
    let home = std::env::temp_dir().join(format!("flash-narrate-{}",std::process::id()));
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    let planner = CLAUDE.replace("open https://x.com/home\\ngather",
        "progress Checking the feed.\\nprogress Another update.\\nopen https://x.com/home\\ngather");
    fs::write(bin.join("claude"),planner).unwrap();
    fs::set_permissions(bin.join("claude"),fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap()).join("speak"),home.join("speak")).unwrap();
    std::env::set_var("HOME",&home);
    let (tx,rx) = mpsc::channel();
    let host = Arc::new(SlowSpeaker {desk: Desk(Mutex::default(), Mutex::new(tx)),
        attempts: AtomicUsize::new(0), release: Default::default()});
    let app = Runtime::new(host.clone(),home.clone());
    app.configure("haiku".into(),"Brief.".into(),false).unwrap();
    app.settings("zoey",70,true).unwrap();
    app.start_voice("speak".into());
    let next = || rx.recv_timeout(Duration::from_secs(30)).unwrap();
    while next()["value"]["ready"] != true {}
    app.warm();
    while next()["kind"] != "brain" {}
    app.hear("Open Twitter, find the best art post and save it").unwrap();
    let mut waiting = false;
    let mut updates = 0;
    loop {
        let e = next();
        match e["kind"].as_str().unwrap() {
            "waiting_for_device" => waiting = true,
            "status" if e["value"] == "Checking the feed." || e["value"] == "Another update." => updates += 1,
            "audio" | "error" => panic!("{e}"),
            "end" => {
                assert_eq!(e["value"], "Done");
                assert!(waiting, "Speech never started during work");
                assert_eq!(updates,1);
                assert_eq!(host.desk.0.lock().unwrap().saved,[5]);
                break;
            }
            _ => {}
        }
    }
    *host.release.0.lock().unwrap() = true;
    host.release.1.notify_all();
    let mut delivery = Vec::new();
    // Keep the sink alive through the final worker acknowledgement.
    let mut completed = 0;
    while completed < 2 {
        let e = next();
        assert_ne!(e["kind"],"audio");
        if e["value"]["synthesis_ms"].is_u64() { completed += 1; }
        if e["value"]["first_pcm_ms"].is_u64() {delivery.push(e["value"]["progress"].as_bool().unwrap());}
    }
    assert_eq!(delivery,[true,false]);
    fs::remove_dir_all(home).unwrap();
}

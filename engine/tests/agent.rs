#![cfg(feature = "native")]
//! The whole loop against a scripted Claude and a pretend desktop. One file, one process: it sets HOME.
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

/// Answers by what the message contains. `SLOW` keeps writing until it is interrupted.
const CLAUDE: &str = r#"#!/usr/bin/python3
import sys, json, select, re, time, os
assert sys.argv[sys.argv.index("--model")+1] == "claude-haiku-5-5"
def send(o): sys.stdout.write(json.dumps(o) + "\n"); sys.stdout.flush()
def text(t): send({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": t}}})
log = open(sys.argv[0] + ".log", "a")
for raw in sys.stdin:
    m = json.loads(raw)
    if m["type"] == "control_request":
        send({"type": "result", "is_error": True, "subtype": "interrupted"}); continue
    parts = m["message"]["content"]
    said = parts[-1]["text"]
    # What Flash remembers rides along with every new request. The replies below match the request itself.
    said = "\n".join(l for l in said.split("\n") if not l.startswith(("Now: ", "What you know", "What you did", "- ")))
    log.write(json.dumps({"text": said, "picture": len(parts) > 1}) + "\n"); log.flush()
    head = said.split("\n")[0]
    other = lambda name: re.search(r'\n(\d+) "' + name, said).group(1)
    if "Rehearsal" in said: reply = "done"
    elif "disk fixture" in head: reply = "flash disk\nclick 441 620\nsay Permission granted\ndone"
    elif "permissions fixture" in head: reply = "flash permissions\nkey return\ndone"
    elif "list fixture" in head:
        if "New request" in head: reply = "item Draft\nitem Inbox\nitem Calendar\nitem Notes\nitem Export\nopen Safari\ndone"
        elif "1 Draft — PENDING" in said: reply = "verified 1 Safari visible\ntalk Premature answer\ndone"
        elif "2 Inbox — PENDING" in said: reply = "open Mail\nverified 2 Too early\ndone" if "fresh screen" not in said else "verified 2 Mail visible\nopen Calendar"
        elif "3 Calendar — PENDING" in said: reply = "verified 3 Calendar visible\nopen Notes"
        elif "4 Notes — PENDING" in said: reply = "verified 4 Notes visible\nopen Finder"
        else: reply = "verified 5 Finder visible\ntalk All checked.\ndone"
    elif "ax fixture" in head:
        if "New request" in head: reply = "item Inspect controls\nlook"
        elif "Screen Recording is off" in said: reply = "verified 1 Controls visible\ntalk Checked controls.\ndone"
        else: reply = "talk No controls\ndone"
    elif "hold fixture" in head:
        reply = "item First\nitem Next\nopen Notes" if "New request" in head else "verified 1 Notes visible\ndone" if "1 First — PENDING" in said else "talk Premature answer\ndone"
    elif "finish the second" in head:
        if "New request" in head: reply = "steer " + re.search(r"Unfinished (\d+): hold fixture",said).group(1) + " finish the remaining item"
        elif "1 First — Notes visible" not in said: reply = "talk Lost context\ndone"
        elif "open Calendar" in said: reply = "verified 2 Visible\ntalk Recovered.\ndone"
        else: reply = "open Calendar"
    elif "session isolation" in head:
        reply = "agents" if "New request" in head else "talk " + ("Isolated." if "fixture transcript" in said else "Wrong home.") + "\ndone"
    elif "New request" in head and "now yellow" in head: reply = "steer " + other("wait for me") + " no, it is now yellow\ndone"
    elif "New request" in head and "I did it" in head: reply = "steer " + other("sign in") + " okay I did it\ndone"
    elif "New request" in head and any(t in head for t in ["open youtube", "check my gmail", "draw a cat"]): reply = "wait 0.4\ndone"
    elif "cancel that" in head or head.endswith(": stop"): reply = "stop " + __import__("re").search(r"\n(?:task )?(\d+)", said[said.index("Other tasks"):]).group(1) + "\ndone"
    elif "burst fixture" in head: reply = "".join("task hold this task %d\n" % i for i in range(max(6, os.cpu_count()) + 2)) + "done"
    elif "slow feed" in head and "New request" in head: reply = "scroll 20 30 -40 2\ndone"
    elif "open one and hand over" in head: reply = "open Safari\ntask check alongside\ndone" if "New request" in head else "done"
    elif "stop yourself" in head: reply = "stop " + re.search(r"task (\d+)", head).group(1) + "\ndone" if "New request" in head else "say Nothing is running.\ndone"
    elif "stop the old one" in head: reply = "stop 1\nsay It had already ended.\ndone"
    elif "mumbled order" in head: reply = "ignore" if "New request" in head else "say I will leave it.\ndone"
    elif "check alongside" in head: reply = "talk Ready.\ndone"
    elif "partial failure" in head: reply = "task check alongside\ntask bad badge\ndone"
    elif "hold this task" in head: reply = "wait 15\ndone"
    elif "open notes and scroll up" in head: reply = "open Notes\nwheel 8\ndone" if "New request" in head else "done"
    elif "empty promise" in head: reply = "say Saved it for you.\ndone" if "New request" in head else "key playpause\nsay Saved it.\ndone"
    elif "tell me what" in head: reply = "talk That describes an action.\ndone"
    elif "bad badge" in head: reply = "badge 7.5\ntype unsafe"
    elif "explain architecture" in head: reply = "talk Architecture is how the parts fit together.\ndone"
    elif "scroll up" in head: reply = "wheel 8\ndone"
    elif "scroll down" in head: reply = "wheel -8\ndone"
    elif "show numbers" in head: reply = "badges on"
    elif "press number seven" in head or "press 7" in head: reply = "badge 7"
    elif "click button" in head: reply = "button " + head.split("click button ")[1]
    elif "focus field" in head: reply = "field " + head.split("focus field ")[1]
    elif "New request" in head and "open safari" in head: reply = "open Safari\ndone"
    elif "draw a cat" in head: reply = "open Notes\ndone" if "New request" in head else "done"
    elif "five things" in head:
        text("".join("task parallel probe %d\n" % i for i in range(5)))
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            lines = open(sys.argv[0] + ".log").readlines()
            if len({json.loads(l)["text"].split("\n")[0][:50] for l in lines if "New request" in l and "parallel probe" in l}) >= 5: break
            time.sleep(0.01)
        else: raise AssertionError("children stalled behind parent")
        reply = "done"
    elif "parallel probe" in head and "New request" in head: reply = "wait 0.4\ndone"
    elif "three things" in head: reply = "task open youtube\ntask check my gmail\ntask draw a cat\ndone"
    elif "You are paused" in said: reply = "flash resume\ndone" if "listen to me again" in head else "open Safari\ndone"
    elif "take a break" in head: reply = "flash pause\ndone"
    elif "You had just asked them" in said: reply = "answer " + ("yes" if "go right ahead" in head else "no") + "\ndone"
    elif "hunter" in head: reply = "private\ntalk Please type that yourself.\ndone"
    elif "guide me" in head: reply = "say Use the button.\ndone" if "Blocked in guide mode" in said else "guide\nclick 40 40\ntype unsafe"
    elif "concurrent press" in head and "New request" in head: reply = "click 42 42\ndone"
    elif "direct button" in head and "New request" in head: reply = "click 40 40\ntype unsafe"
    elif "outdated coordinates" in head and "New request" in head: reply = "click 23 23\ntype unsafe"
    elif "stale button" in head and "New request" in head: reply = "click 41 41\ntype unsafe"
    elif "what color" in said: reply = "talk Blue.\ndone" if len(parts) > 1 else "look"
    elif "Every part of it there now" in said: reply = "done"
    elif "now yellow" in said: reply = "click 30 30\ndone"
    elif "wait for me" in said:
        text("click 5 5\n")
        while not select.select([sys.stdin], [], [], 0.02)[0]: text("\n")
        continue
    elif "open chrome" in said: reply = "open Google Chrome\nscroll 10 10 -5\ndone"
    elif "send it to mom" in said: reply = "confirm Send this to Mom?\nclick 900 900\ndone"
    elif "place the window" in head: reply = "arrange right\ndone"
    elif "press send" in said: reply = "click 900 900\ntype after\ndone"
    elif "broken" in said: reply = "open Nothing\ntype secret plans\ndone"
    elif "capital" in said: reply = "talk Tokyo.\ndone"
    elif "play the music" in said: reply = "key playpause\ndone"
    elif "talking to bob" in said: reply = "ignore"
    elif "in a second" in said: reply = "later 1s drink water\nlater every 10m stretch\ndone"
    elif "drink water" in said: reply = "talk Time to drink water.\ndone"
    elif "cloud" in said: reply = "run touch ~/left-behind\ndone"
    elif "sign in" in said and "They added" not in said: reply = "handoff Sign in, then tell me."
    else: reply = "done"
    for i in range(0, len(reply), 3): text(reply[i:i+3])
    if "delayed finish" in head and "New request" in head: time.sleep(0.24)
    send({"type": "result", "is_error": False})
"#;

struct Desk(Mutex<mpsc::Sender<Value>>, std::sync::atomic::AtomicUsize, std::sync::atomic::AtomicUsize);
impl Host for Desk {
    fn emit(&self, v: Value) {
        let _ = self.0.lock().unwrap().send(v);
    }
    fn native(&self, c: Value) -> Result<Value> {
        match c["cmd"].as_str().unwrap() {
            "permissions" => Ok(json!({"access":true,"screen":std::env::var_os("FLASH_DENY_SCREEN").is_none()})),
            "room" if c["on"] == true && std::env::var_os("FLASH_DENY_SCREEN").is_some() =>
                Err("Screen & System Audio Recording is off.".into()),
            "reaction" if std::env::var_os("FLASH_TEST_NO_CHANGE").is_some() => Ok(json!({"changed":false})),
            "reaction" => {
                assert!(std::env::var_os("FLASH_TEST_LATE_RESULT").is_none(), "restarted repaint wait after a slow result");
                assert!(c["timeout_ms"].as_u64().unwrap() <= 180);
                std::thread::sleep(Duration::from_millis(16));
                Ok(json!({"changed":true}))
            }
            "look" => Ok(json!({"image":"/9j/","width":1280,"height":800,"hash":format!("{:?}", Instant::now()),"app":"Finder","title":"","time":""})),
            "front_window" => Ok(json!([12, 34])),
            "arrange" => {
                assert_eq!(c["expected"], json!([12, 34]));
                self.emit(json!({"verb":"arrange","text":c["place"]}));
                Ok(json!({"verified":true,"note":"Window placed"}))
            }
            "read" if c["exact"] == true => Ok(json!({"pid":12,"window":34,"title":self.2.load(std::sync::atomic::Ordering::SeqCst),"complete":true,"controls":[
                {"key":"good","role":"AXButton","label":"Reply"},
                {"key":"good","role":"AXTextField","label":"Subject","field":true},
                {"key":"one","role":"AXButton","label":"Save"},
                {"key":"two","role":"AXButton","label":"Save"}
            ]})),
            "scroll_slice" => {
                assert_eq!(c["expected"], json!([12, 34]));
                assert!(c["seconds"].as_f64().unwrap() <= 0.201);
                self.emit(json!({"verb":"slice","pixels":c["pixels"]}));
                std::thread::sleep(Duration::from_millis(80));
                Ok(json!({"anchor":[20,30,0,0,1100,800]}))
            }
            "scroll_here" => {
                assert_eq!(c["expected"], json!([12, 34]));
                self.emit(json!({"verb":"scroll","text":c["lines"].to_string()}));
                Ok(json!({"sent": true}))
            }
            "motion" => Ok(json!({"tick":5,"major":if std::env::var_os("FLASH_TEST_STALE").is_some() { 2 } else { 1 }})),
            "read" => Ok(json!({"pid":12,"window":34,"motion":{"major":1},"app":"Finder","title":format!("Desktop {}",self.2.load(std::sync::atomic::Ordering::SeqCst)),"time":"","controls":[{"key":"parallel","role":"AXButton","label":"Parallel","x":42,"y":42},{"key":"good","role":"AXButton","label":"Next","x":40,"y":40},{"key":"stale","role":"AXButton","label":"Back","x":41,"y":41}],"items":["button \"Send\" 900 900"]})),
            "spot" => Ok(if c["at"] == json!([900.0, 900.0]) { json!({"role":"AXButton","label":"Send","app":"Messages"}) } else { json!({}) }),
            "number" => Ok(json!({"key":"good","role":"AXButton","label":"Next"})),
            "press" if c["key"] == "parallel" => {
                use std::sync::atomic::Ordering;
                self.1.fetch_add(1, Ordering::SeqCst);
                let start = Instant::now();
                while self.1.load(Ordering::SeqCst) < 5 {
                    if start.elapsed() > Duration::from_secs(4) {
                        return Err("Press calls were serialized".into());
                    }
                    std::thread::sleep(Duration::from_millis(3));
                }
                self.2.fetch_add(1, Ordering::SeqCst);
                self.emit(json!({"verb":"press","text":"parallel"}));
                Ok(json!({}))
            }
            "press" => {
                if c["key"] == "good" && std::env::var_os("FLASH_TEST_NO_CHANGE").is_none()
                    && std::env::var_os("FLASH_TEST_OTHER_MOTION").is_none() {
                    self.2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                self.emit(json!({"verb":"press","text":c["key"]}));
                if c["key"] == "good" { Ok(json!({})) } else { Err("stale".into()) }
            }
            "act" => {
                let failed = c["text"] == "Nothing";
                let opened = c["text"] == "safari" || c["text"] == "Safari";
                let media = c["text"] == "playpause";
                self.emit(c);
                if failed { Err("no app called Nothing is installed".into()) } else { Ok(json!({"note": if media { "sent" } else if opened { "Safari is in front" } else { "" }})) }
            }
            "disk" | "everything" => {
                assert_eq!(c["includeDisk"], c["cmd"] == "disk");
                self.emit(json!({"verb":c["cmd"],"text":""}));
                Ok(json!({"disk":"denied"}))
            }
            "clock" => Ok(json!(0)),
            _ => Ok(json!(true)),
        }
    }
    fn pcm(&self, _: &[f32]) -> f64 {
        0.
    }
}

#[test]
fn requests_run_side_by_side_finish_for_real_and_never_ask() {
    let home = std::env::temp_dir().join(format!("flash-agent-{}", std::process::id()));
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("claude"), CLAUDE).unwrap();
    fs::set_permissions(bin.join("claude"), fs::Permissions::from_mode(0o755)).unwrap();
    std::env::set_var("HOME", &home);
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Desk(Mutex::new(tx), std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0))), home.clone());
    app.configure("haiku".into(), "Brief.".into(), false).unwrap();
    app.warm();
    let next = || { let e: Value = rx.recv_timeout(Duration::from_secs(10)).expect("Nothing happened"); if std::env::var_os("FLASH_TEST_TRACE").is_some() { eprintln!("{e}"); } e };
    // Everything up to the end of a request: what was done, said or asked.
    let finish = |answer: Option<bool>| {
        let mut seen = Vec::new();
        loop {
            let e = next();
            if e["kind"] == "begin" {
                continue;
            }
            match e["kind"].as_str() {
                None => seen.push(format!("{} {}", e["verb"].as_str().unwrap(), e["text"].as_str().unwrap()).trim().to_owned()),
                Some("delta") => seen.push(format!("says {}", e["value"].as_str().unwrap().trim())),
                Some("review") => {
                    seen.push(format!("asks {}", e["value"]["preview"].as_str().unwrap()));
                    if let Some(yes) = answer {
                        app.hear(if yes { "sure, go right ahead" } else { "rather not" }).unwrap();
                    }
                }
                Some("end" | "error" | "drop") => {
                    let value = e["value"].as_str().map(str::to_owned).unwrap_or_else(|| e["value"].to_string());
                    seen.push(format!("{} {value}", e["kind"].as_str().unwrap()));
                    return seen;
                }
                _ => {}
            }
        }
    };
    while next()["kind"] != "brain" {}
    // It may try again its own way, but only these steps, and it ends as an error, never as done.
    let fails = |seen: Vec<String>, only: &[&str]| {
        let (end, steps) = seen.split_last().unwrap();
        assert!(end.starts_with("error "), "{seen:?}");
        assert!(steps.iter().all(|s| only.contains(&s.as_str())) && only.iter().all(|o| steps.iter().any(|s| s == o)), "{seen:?}");
        steps.len()
    };

    let fixture = home.join("sandbox/.claude/projects/demo");
    fs::create_dir_all(&fixture).unwrap();
    fs::write(fixture.join("a.jsonl"), r#"{"type":"user","cwd":"/demo","message":{"role":"user","content":"fixture transcript"}}"#).unwrap();
    std::env::set_var("FLASH_SHELL_HOME", home.join("sandbox"));
    app.hear("disk fixture").unwrap();
    assert_eq!(finish(None), ["disk", "says Full Disk Access is open. Only you can approve the switch for Flash.", "end Needs approval"]);
    for _ in 0..6 {
        app.hear("disk fixture").unwrap();
        assert_eq!(finish(None), ["drop "]);
    }
    app.hear("permissions fixture").unwrap();
    assert_eq!(finish(None), ["everything", "says I requested the available permissions. macOS handles approval.", "end Needs approval"]);
    app.hear("permissions fixture").unwrap();
    assert_eq!(finish(None), ["drop "]);
    assert!(app.recent_history().unwrap().iter().all(|s| !s.contains("fixture")));
    app.hear("list fixture").unwrap();
    assert_eq!(finish(None), ["open Safari", "open Mail", "open Calendar", "open Notes", "open Finder", "says All checked.", "end Done"]);
    std::env::set_var("FLASH_DENY_SCREEN", "1");
    app.hear("ax fixture").unwrap();
    assert_eq!(finish(None), ["says Checked controls.", "end Done"]);
    assert!(!home.join("resume.json").exists());
    std::env::remove_var("FLASH_DENY_SCREEN");
    app.hear("hold fixture").unwrap();
    assert_eq!(finish(None), ["open Notes", "end Not finished"]);
    app.hear("finish the second").unwrap();
    assert_eq!(finish(None), ["open Calendar", "says Recovered.", "end Done"]);
    app.hear("session isolation").unwrap();
    assert_eq!(finish(None), ["says Isolated.", "end Done"]);
    std::env::remove_var("FLASH_SHELL_HOME");

    for phrase in ["open safari", "press number seven", "show numbers", "scroll down"] {
        app.hear(&format!("tell me what {phrase} means")).unwrap();
        assert_eq!(finish(None), ["says That describes an action.", "end Done"]);
    }
    app.hear("explain architecture").unwrap();
    assert_eq!(finish(None), ["says Architecture is how the parts fit together.", "end Done"]);
    app.hear("bad badge").unwrap();
    fails(finish(None), &[]);
    app.hear("guide me through this").unwrap();
    assert_eq!(finish(None), ["says Use the button.", "end Done"]);
    for (request, expected) in [("scroll up", "scroll 8"), ("scroll down", "scroll -8")] {
        app.hear(request).unwrap();
        assert_eq!(finish(None), [expected, "end Scroll sent"]);
    }
    app.hear("direct button").unwrap();
    assert_eq!(finish(None), ["press good", "end Done"]);
    if std::env::var_os("FLASH_BENCH_REACTION").is_some() {
        let mut elapsed = Vec::new();
        for _ in 0..9 {
            let start = Instant::now();
            app.hear("direct button").unwrap();
            assert_eq!(finish(None), ["press good", "end Done"]);
            elapsed.push(start.elapsed().as_micros());
        }
        elapsed.sort();
        println!("press-to-finish workload us {elapsed:?}");
    }
    std::env::set_var("FLASH_TEST_LATE_RESULT", "1");
    app.hear("direct button delayed finish").unwrap();
    assert_eq!(finish(None), ["press good", "end Done"]);
    std::env::remove_var("FLASH_TEST_LATE_RESULT");
    std::env::set_var("FLASH_TEST_NO_CHANGE", "1");
    app.hear("direct button").unwrap();
    assert_eq!(fails(finish(None), &["press good"]), 1, "A press that did nothing is never repeated");
    std::env::remove_var("FLASH_TEST_NO_CHANGE");
    std::env::set_var("FLASH_TEST_OTHER_MOTION", "1");
    app.hear("direct button").unwrap();
    assert_eq!(fails(finish(None), &["press good"]), 1, "A press that did nothing is never repeated");
    std::env::remove_var("FLASH_TEST_OTHER_MOTION");
    std::env::set_var("FLASH_TEST_STALE", "1");
    app.hear("outdated coordinates").unwrap();
    fails(finish(None), &[]);
    std::env::remove_var("FLASH_TEST_STALE");
    app.hear("stale button").unwrap();
    assert_eq!(fails(finish(None), &["press stale"]), 1);
    if std::env::var_os("FLASH_BENCH_OPEN").is_some() {
        for (phrase, target) in [("open safari", "safari"), ("open safari and wait", "Safari")] {
        let mut timings = Vec::new();
        for _ in 0..25 {
            let start = Instant::now();
            app.hear(phrase).unwrap();
            loop {
                let e = next();
                assert_ne!(e["kind"], "error");
                if e["verb"] == "open" {
                    assert_eq!(e["text"], target);
                    timings.push(start.elapsed().as_micros());
                    break;
                }
            }
            assert_eq!(finish(None), ["end Done"]);
        }
        timings.sort_unstable();
        println!("Fake desktop {phrase} dispatch (us): {timings:?}");
        }
    }
    // Lines run in order, as one request.
    app.hear("open chrome and scroll").unwrap();
    assert_eq!(finish(None), ["open Google Chrome", "scroll", "end Done"]);
    app.hear("what is the capital of Japan").unwrap();
    assert_eq!(finish(None), ["says Tokyo.", "end Done"]);
    // Nothing ran, so "Saved it for you" is never heard. The second reply does the work.
    app.hear("empty promise").unwrap();
    let heard = finish(None);
    assert!(!heard.iter().any(|h| h.contains("for you")) && heard.len() > 1, "{heard:?}");
    // The screen comes as text. A picture only when the model asks for one.
    app.hear("what color is the sky in the picture").unwrap();
    assert_eq!(finish(None), ["says Blue.", "end Done"]);
    // Revoke between requests, then restore without another spoken turn.
    std::env::set_var("FLASH_DENY_SCREEN", "1");
    app.mac_sound(false).unwrap();
    assert_eq!(app.mac_sound(true).unwrap_err(), "Screen & System Audio Recording is off.");
    app.hear("what color is the sky in the picture").unwrap();
    let mut card = None;
    let mut granted = None;
    let mut answer = false;
    loop {
        let e = next();
        match e["kind"].as_str() {
            Some("begin") => assert!(card.replace(e["id"].clone()).is_none()),
            Some("permission") if e["value"]["granted"] != true => {
                assert_eq!(e["value"]["name"], "screen");
                std::thread::sleep(Duration::from_secs(1));
                assert!(home.join("resume.json").exists());
                granted = Some(Instant::now());
                std::env::remove_var("FLASH_DENY_SCREEN");
            }
            Some("permission") => {
                assert_eq!(Some(&e["id"]), card.as_ref());
                let delay = granted.unwrap().elapsed();
                println!("Grant to resume {delay:?}");
                assert!(delay < Duration::from_millis(300));
            }
            Some("delta") => answer |= e["value"].as_str().unwrap().contains("Blue"),
            Some("waiting" | "error" | "drop") => panic!("{e}"),
            Some("end") => {
                assert_eq!(Some(&e["id"]), card.as_ref());
                assert!(answer && granted.is_some() && !home.join("resume.json").exists());
                break;
            }
            _ => {}
        }
    }
    app.mac_sound(true).unwrap();
    app.mac_sound(false).unwrap();
    // Even a previously learned request needs a fresh model decision.
    fs::write(home.join("habits.json"), r#"[["play the music",["key mute"]]]"#).unwrap();
    let repeats = if std::env::var_os("FLASH_BENCH_REACTION").is_some() { 21 } else { 1 };
    let mut replay = Vec::new();
    for i in 0..=repeats {
        let asked = Instant::now();
        app.hear("play the music").unwrap();
        assert_eq!(finish(None), ["key playpause", "end Key sent"]);
        if i > 0 { replay.push(asked.elapsed().as_micros()); }
    }
    replay.sort_unstable();
    println!("repeated planner command us {replay:?}");
    app.hear("I am talking to bob").unwrap();
    assert_eq!(finish(None), ["drop "]);

    // A yes covers the click it was asked for. A no ends the rest of the reply.
    app.hear("send it to mom").unwrap();
    // Any way of saying yes works, because the planner reads it. Both cards end.
    let mut seen = finish(Some(true));
    seen.extend(finish(None));
    assert_eq!(seen[0], "asks Send this to Mom?");
    assert_eq!(seen.iter().filter(|s| *s == "click").count(), 1);
    assert_eq!(seen.iter().filter(|s| *s == "end Done").count(), 2, "{seen:?}");
    app.hear("send it to mom").unwrap();
    let mut seen = finish(Some(false));
    seen.extend(finish(None));
    assert!(!seen.iter().any(|s| s == "click") && seen.iter().any(|s| s == "end Stopped"), "{seen:?}");
    app.hear("send it to mom").unwrap();
    let grant = loop {
        let event = next();
        if event["kind"] == "review" { break event["value"]["grant"].as_u64().unwrap(); }
    };
    // A pause closes the question, and nothing said meanwhile acts, whatever the planner writes.
    app.hear("take a break").unwrap();
    let mut seen = finish(None);
    seen.extend(finish(None));
    assert!(seen.iter().any(|s| s == "end Stopped") && !seen.iter().any(|s| s == "click"), "{seen:?}");
    assert!(app.approve(grant, true).is_err());
    app.hear("yes").unwrap();
    assert_eq!(finish(None), ["drop "]);
    app.hear("listen to me again").unwrap();
    assert_eq!(finish(None), ["end Done"]);
    // Sending is what they asked for. Only money and erasing for good ever ask.
    app.hear("press send").unwrap();
    assert_eq!(finish(None), ["click", "type after", "end Done"]);
    app.hear("place the window").unwrap();
    assert_eq!(finish(None), ["arrange right", "end Done"]);

    // After a failed step nothing that depended on it runs.
    app.hear("something broken").unwrap();
    assert!(fails(finish(None), &["open Nothing"]) <= 4);
    app.hear("clean the cloud").unwrap();
    // Commands have the whole Mac.
    assert_eq!(finish(None), ["end Done"]);
    assert!(home.join("left-behind").exists());

    // New words are a new task beside the running one. Words about a running task steer it.
    app.hear("wait for me, click blue").unwrap();
    while next()["verb"] != "click" {}
    app.hear("no, it is now yellow").unwrap();
    let mut ends = 0;
    let mut clicks = 0;
    while ends < 2 {
        let e = next();
        ends += (e["kind"] == "end") as usize;
        clicks += (e["verb"] == "click") as usize;
    }
    assert_eq!(clicks, 1, "The steered task clicked once more, the steering one did nothing");

    // Separate things in one sentence run at the same time, each as its own task.
    app.hear("do three things at once").unwrap();
    let (mut begun, mut ended) = (0, 0);
    while ended < 4 {
        let e = next();
        assert_ne!(e["kind"], "error", "{e}");
        begun += (e["kind"] == "begin") as usize;
        ended += (e["kind"] == "end") as usize;
    }
    assert_eq!(begun, 4);

    // "Stop" is a request like any other. The planner ends the running task and the next one works.
    app.hear("wait for me again").unwrap();
    while next()["verb"] != "click" {}
    let asked = Instant::now();
    app.hear("stop").unwrap();
    let mut ends = [finish(None).pop().unwrap(), finish(None).pop().unwrap()];
    ends.sort();
    assert_eq!(ends, ["end Done", "end Stopped"]);
    assert!(asked.elapsed() < Duration::from_millis(600), "{:?}", asked.elapsed());
    app.hear("what is the capital of Japan").unwrap();
    assert_eq!(finish(None), ["says Tokyo.", "end Done"]);

    // A step only the person may do waits for them.
    app.hear("sign in to my bank").unwrap();
    while next()["kind"] != "waiting" {}
    // The planner reads their next words and passes them to the waiting task. Both end.
    app.hear("okay I did it").unwrap();
    assert_eq!((finish(None), finish(None)), (vec!["end Done".to_owned()], vec!["end Done".to_owned()]));

    // A reminder comes back by itself, once. A repeating one stays saved.
    app.hear("remind me in a second").unwrap();
    assert_eq!(finish(None), ["end Done"]);
    assert_eq!(finish(None), ["says Time to drink water.", "end Done"]);
    let saved: Vec<Value> = serde_json::from_slice(&fs::read(home.join("later.json")).unwrap()).unwrap();
    assert!(saved.len() == 1 && saved[0]["words"] == "stretch" && saved[0]["every"] == 600);

    // The planner, not a word list, says when words hold a password. Then nothing is kept on disk.
    app.hear("my password is hunter two").unwrap();
    assert_eq!(finish(None), ["says Please type that yourself.", "end Done"]);
    assert!(!fs::read_to_string(home.join("journal.txt")).unwrap_or_default().contains("hunter"));
    let log = fs::read_to_string(bin.join("claude.log")).unwrap();
    let messages: Vec<Value> = log.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let primed = messages.iter().filter(|m| m["text"].as_str().unwrap().contains("Rehearsal") && m["text"].as_str().unwrap().contains("whether")).count();
    let requests = messages.iter().filter(|m| m["text"].as_str().unwrap().starts_with("New request")).count();
    // Every session is greeted before its first request, those of a burst too.
    assert!(primed <= 12 && requests > 18, "Sessions are kept and reused, {primed} started for {requests} requests");
    let pictures: Vec<&Value> = messages.iter().filter(|m| m["picture"] == true).collect();
    // A picture goes along when it asks for one, or when a step just failed.
    assert_eq!(pictures.iter().filter(|p| p["text"].as_str().unwrap().contains("what color")).count(), 2);
    assert!(pictures.iter().all(|p| ["what color", "did not work", "not run", "the last step failed"].iter().any(|w| p["text"].as_str().unwrap().contains(w))), "{pictures:?}");
    let work: Vec<&str> = messages.iter().map(|m| m["text"].as_str().unwrap()).filter(|t| !t.contains("Rehearsal")).collect();
    assert!(work.iter().all(|t| t.contains("button \"Send\" 900 900")));
    let side = work.iter().find(|t| t.lines().next().unwrap().contains("check my gmail")).unwrap();
    assert!(side.contains("Other tasks running at the same time") && side.contains("open youtube"), "{side}");
    assert_eq!(work.iter().filter(|t| t.starts_with("New request") && t.lines().next().unwrap().contains("play the music")).count(), repeats + 1, "Each request goes through Claude");
    let steered = work.iter().find(|t| t.contains("They added: no, it is now yellow")).unwrap();
    assert!(steered.contains("They added: no, it is now yellow") && steered.contains("click 5 5") && steered.contains("cut your last reply short"));
    app.hear("show numbers").unwrap();
    assert_eq!(finish(None), ["end Done"]);
    app.hear("press number seven").unwrap();
    assert_eq!(finish(None), ["press good", "end Press sent"]);
    app.hear("click button reply").unwrap();
    assert_eq!(finish(None), ["press good", "end Press sent"]);
    app.hear("focus field subject").unwrap();
    assert_eq!(finish(None), ["press good", "end Done"]);
    app.hear("click button save").unwrap();
    fails(finish(None), &[]);
    app.hear("click button rep").unwrap();
    fails(finish(None), &[]);
    app.hear("press 7").unwrap();
    assert_eq!(finish(None), ["press good", "end Press sent"]);
    for i in 1..=5 {
        app.hear(&format!("concurrent press {i}")).unwrap();
    }
    let (mut ends, mut pressed) = (0, 0);
    while ends < 5 {
        let event = next();
        assert_ne!(event["kind"], "error", "{event}");
        assert_ne!(event["verb"], "click");
        ends += (event["kind"] == "end") as usize;
        pressed += (event["verb"] == "press") as usize;
    }
    assert_eq!(pressed, 5);
    let log = fs::read_to_string(bin.join("claude.log")).unwrap();
    for phrase in ["scroll up", "scroll down", "click button reply", "show numbers", "press number seven", "focus field subject", "press 7", "click button save", "click button rep"] {
        assert!(log.contains(phrase), "Did not reach planner: {phrase}");
    }
    app.hear("open notes and scroll up").unwrap();
    assert_eq!(finish(None), ["open Notes", "scroll 8", "end Done"]);
    let started = Instant::now();
    app.hear("do five things at once").unwrap();
    let mut active = std::collections::HashSet::new();
    let (mut peak, mut completed) = (0, 0);
    while completed < 6 {
        let e = next();
        match e["kind"].as_str() {
            Some("begin") if e["value"]["goal"].as_str().unwrap().starts_with("parallel probe") => {
                assert!(active.insert(e["id"].as_u64().unwrap()));
                peak = peak.max(active.len());
                if peak == 5 { println!("All five children active after {:?}", started.elapsed()); }
            }
            Some("end") => {
                assert_eq!(e["value"], "Done");
                active.remove(&e["id"].as_u64().unwrap());
                completed += 1;
            }
            Some("error") => panic!("{e}"),
            _ => {}
        }
    }
    assert_eq!(peak, 5);
    assert!(active.is_empty());
    for i in 0..6 {
        app.hear(&format!("hold this task {i}")).unwrap();
        while next()["kind"] != "begin" {}
    }
    // Six work, and the words still reach the planner, which ends the one they meant.
    app.hear("cancel that").unwrap();
    let mut seen = [finish(None), finish(None)].concat();
    seen.sort();
    assert_eq!(seen, ["end Done", "end Stopped"]);
    app.stop(None);
    for _ in 0..5 {
        assert_eq!(finish(None), ["end Stopped"]);
    }
    // New requests get a turn before the ongoing scroll ends. The original
    // scroll must also finish and send the exact distance once.
    app.hear("slow feed").unwrap();
    let scroll = loop {
        let e = next();
        if e["kind"] == "begin" { break e["id"].clone(); }
    };
    let mut pixels = 0;
    let mut alongside = 0;
    loop {
        let e = next();
        assert!(!matches!(e["kind"].as_str(), Some("error" | "drop")), "{e}");
        if e["verb"] == "slice" {
            if pixels == 0 {
                for i in 0..4 { app.hear(&format!("check alongside {i}")).unwrap(); }
            }
            pixels += e["pixels"].as_i64().unwrap();
        }
        if e["kind"] == "end" {
            assert_eq!(e["value"], "Done");
            if e["id"] == scroll { break; }
            assert!(pixels > -1600, "new work queued until the last slice");
            alongside += 1;
        }
    }
    assert_eq!((alongside, pixels), (4, -1600));

    // One thing done itself and one task line are two things. The second never waits for another reply.
    app.hear("open one and hand over").unwrap();
    let (mut ends, mut opened, mut ready) = (0, false, false);
    while ends < 2 {
        let e = next();
        assert!(!matches!(e["kind"].as_str(), Some("error" | "drop")), "{e}");
        opened |= e["verb"] == "open";
        ready |= e["kind"] == "delta";
        ends += (e["kind"] == "end" && e["value"] == "Done") as usize;
    }
    assert!(opened && ready);
    // Stopping itself or a finished task is not a failure, and an order ignored once is read again.
    app.hear("stop yourself").unwrap();
    assert_eq!(finish(None), ["says Nothing is running.", "end Done"]);
    app.hear("stop the old one").unwrap();
    assert_eq!(finish(None), ["says It had already ended.", "end Done"]);
    app.hear("mumbled order").unwrap();
    assert_eq!(finish(None), ["says I will leave it.", "end Done"]);

    // A split cannot report success just because both children started.
    app.hear("partial failure").unwrap();
    let mut parent = Value::Null;
    let mut outcomes = 0;
    loop {
        let e = next();
        if e["kind"] == "begin" && e["value"]["parent"].is_null() { parent = e["id"].clone(); }
        if matches!(e["kind"].as_str(), Some("end" | "error")) {
            if e["id"] == parent {
                assert_eq!(outcomes, 2);
                assert_eq!(e["value"], "Not finished");
                break;
            }
            outcomes += 1;
        }
    }

    // Every worker busy and two more children queued cannot monopolize the inbox.
    let workers = std::thread::available_parallelism().map_or(6, usize::from).max(6);
    app.hear("burst fixture").unwrap();
    let mut children = 0;
    while children < workers {
        let e = next();
        if e["kind"] == "begin" {
            if e["value"]["parent"].is_null() { parent = e["id"].clone(); }
            else { assert_eq!(e["value"]["parent"], parent); children += 1; }
        }
    }
    let started = Instant::now();
    app.hear("check alongside").unwrap();
    assert_eq!(finish(None), ["says Ready.", "end Done"]);
    assert!(started.elapsed() < Duration::from_secs(3));
    app.stop(Some(parent.as_u64().unwrap()));
    for _ in 0..=workers { assert_eq!(finish(None), ["end Stopped"]); }
    app.hear("check alongside").unwrap();
    assert_eq!(finish(None), ["says Ready.", "end Done"]);

    // Cancel a single child. Its siblings must finish independently.
    app.hear("do three things at once").unwrap();
    let mut siblings = Vec::new();
    while siblings.len() < 3 {
        let event = next();
        if event["kind"] != "begin" { continue; }
        if event["value"]["parent"].is_null() { parent = event["id"].clone(); }
        else { siblings.push(event["id"].as_u64().unwrap()); }
    }
    let cancelled = siblings[0];
    app.stop(Some(cancelled));
    loop {
        let e = next();
        assert!(!matches!(e["kind"].as_str(), Some("error" | "drop")), "{e}");
        if e["kind"] != "end" { continue; }
        if e["id"] == parent {
            assert!(siblings.is_empty());
            assert_eq!(e["value"], "Not finished");
            break;
        }
        let id = e["id"].as_u64().unwrap();
        assert!(siblings.contains(&id));
        siblings.retain(|s| *s != id);
        assert_eq!(e["value"], if id == cancelled { "Stopped" } else { "Done" });
    }
    let restart = home.join("restart");
    fs::create_dir_all(&restart).unwrap();
    let saved = restart.join("resume.json");
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    fs::write(&saved, json!({"words":"what is the capital of Japan","at":at}).to_string()).unwrap();
    let (tx, events) = mpsc::channel();
    let brain = Arc::new(flash_engine::brain::Brain::default());
    brain.configure("haiku", "Brief.").unwrap();
    let restored = Runtime::with_brain(Arc::new(Desk(Mutex::new(tx), Default::default(), Default::default())), restart, brain);
    let mut cards = 0;
    let mut answered = false;
    loop {
        let event = events.recv_timeout(Duration::from_secs(10)).unwrap();
        match event["kind"].as_str() {
            Some("begin") => cards += 1,
            Some("delta") => answered |= event["value"].as_str().unwrap().contains("Tokyo"),
            Some("error" | "waiting") => panic!("{event}"),
            Some("end") => break,
            _ => {}
        }
    }
    assert_eq!(cards, 1);
    assert!(answered && !saved.exists());
    drop(restored);
    fs::remove_dir_all(home).unwrap();
}

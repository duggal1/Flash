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
import sys, json, select, re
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
    if "Get ready" in said: reply = "done"
    elif "New request" in head and "now yellow" in head: reply = "steer " + other("wait for me") + " no, it is now yellow\ndone"
    elif "New request" in head and "I did it" in head: reply = "steer " + other("sign in") + " okay I did it\ndone"
    elif "New request" in head and any(t in head for t in ["open youtube", "check my gmail", "draw a cat"]): reply = "wait 0.4\ndone"
    elif "open safari" in head: reply = "open Safari\ndone"
    elif "draw a cat" in head: reply = "sketch circle 60 60 30 black\ndone"
    elif "three things" in head: reply = "task open youtube\ntask check my gmail\ntask draw a cat\ndone"
    elif "guide me" in head: reply = "say Use the button.\ndone" if "Blocked in guide mode" in said else "click 40 40\ntype unsafe"
    elif "concurrent press" in head and "New request" in head: reply = "click 42 42\ndone"
    elif "direct button" in head and "New request" in head: reply = "click 40 40\ntype unsafe"
    elif "stale button" in head and "New request" in head: reply = "click 41 41\ntype unsafe"
    elif "what color" in said: reply = "say Blue.\ndone" if len(parts) > 1 else "look"
    elif "is finished, reply done" in said: reply = "done"
    elif "now yellow" in said: reply = "click 30 30\ndone"
    elif "wait for me" in said:
        text("click 5 5\n")
        while not select.select([sys.stdin], [], [], 0.02)[0]: text("\n")
        continue
    elif "open chrome" in said: reply = "open Google Chrome\nscroll 10 10 -5\ndone"
    elif "send it to mom" in said: reply = "confirm Send this to Mom?\nclick 900 900\ndone"
    elif "press send" in said: reply = "click 900 900\ntype after\ndone"
    elif "broken" in said: reply = "open Nothing\ntype secret plans\ndone"
    elif "capital" in said: reply = "say Tokyo.\ndone"
    elif "play the music" in said: reply = "key playpause\ndone"
    elif "talking to bob" in said: reply = "ignore"
    elif "in a second" in said: reply = "later 1s drink water\nlater every 10m stretch\ndone"
    elif "drink water" in said: reply = "say Time to drink water.\ndone"
    elif "cloud" in said: reply = "run rm -rf ~\ndone"
    elif "sign in" in said and "They added" not in said: reply = "handoff Sign in, then tell me."
    else: reply = "done"
    for i in range(0, len(reply), 3): text(reply[i:i+3])
    send({"type": "result", "is_error": False})
"#;

struct Desk(Mutex<mpsc::Sender<Value>>, std::sync::atomic::AtomicUsize);
impl Host for Desk {
    fn emit(&self, v: Value) {
        let _ = self.0.lock().unwrap().send(v);
    }
    fn native(&self, c: Value) -> Result<Value> {
        match c["cmd"].as_str().unwrap() {
            "look" => Ok(json!({"image":"/9j/","width":1280,"height":800,"hash":format!("{:?}", Instant::now()),"app":"Finder","title":"","time":""})),
            "read" if c["exact"] == true => Ok(json!({"complete":true,"controls":[
                {"key":"good","role":"AXButton","label":"Reply"},
                {"key":"good","role":"AXTextField","label":"Subject","field":true},
                {"key":"one","role":"AXButton","label":"Save"},
                {"key":"two","role":"AXButton","label":"Save"}
            ]})),
            "read" => Ok(json!({"app":"Finder","title":"Desktop","time":"","controls":[{"key":"parallel","role":"AXButton","label":"Parallel","x":42,"y":42},{"key":"good","role":"AXButton","label":"Next","x":40,"y":40},{"key":"stale","role":"AXButton","label":"Back","x":41,"y":41}],"items":["button \"Send\" 900 900"]})),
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
                self.emit(json!({"verb":"press","text":"parallel"}));
                Ok(json!({}))
            }
            "press" => {
                self.emit(json!({"verb":"press","text":c["key"]}));
                if c["key"] == "good" { Ok(json!({})) } else { Err("stale".into()) }
            }
            "act" => {
                let failed = c["text"] == "Nothing";
                let media = c["text"] == "playpause";
                self.emit(c);
                if failed { Err("no app called Nothing is installed".into()) } else { Ok(json!({"note": if media { "sent" } else { "" }})) }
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
    let app = Runtime::new(Arc::new(Desk(Mutex::new(tx), std::sync::atomic::AtomicUsize::new(0))), home.clone());
    app.configure("haiku".into(), "Brief.".into(), false).unwrap();
    app.warm();
    let next = || rx.recv_timeout(Duration::from_secs(10)).expect("Nothing happened");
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
                        app.hear(if yes { "yes" } else { "no" }).unwrap();
                    }
                }
                Some("end" | "error" | "drop") => {
                    seen.push(format!("{} {}", e["kind"].as_str().unwrap(), e["value"].as_str().unwrap()));
                    return seen;
                }
                _ => {}
            }
        }
    };
    while next()["kind"] != "brain" {}

    app.hear("guide me through this").unwrap();
    assert_eq!(finish(None), ["says Use the button.", "end Done"]);
    app.hear("direct button").unwrap();
    assert_eq!(finish(None), ["press good", "end Done"]);
    app.hear("stale button").unwrap();
    assert_eq!(finish(None), ["press stale", "error The last step failed. Completion is unverified."]);
    if std::env::var_os("FLASH_BENCH_OPEN").is_some() {
        let mut timings = Vec::new();
        for _ in 0..25 {
            let _ = fs::remove_file(home.join("habits.json"));
            let start = Instant::now();
            app.hear("open safari").unwrap();
            loop {
                let e = next();
                assert_ne!(e["kind"], "error");
                if e["verb"] == "open" {
                    assert_eq!(e["text"], "Safari");
                    timings.push(start.elapsed().as_micros());
                    break;
                }
            }
            assert_eq!(finish(None), ["end Done"]);
        }
        timings.sort_unstable();
        println!("Fake desktop Safari dispatch (us): {timings:?}");
    }
    // Lines run in order, as one request.
    app.hear("open chrome and scroll").unwrap();
    assert_eq!(finish(None), ["open Google Chrome", "scroll", "end Done"]);
    app.hear("what is the capital of Japan").unwrap();
    assert_eq!(finish(None), ["says Tokyo.", "end Done"]);
    // The screen comes as text. A picture only when the model asks for one.
    app.hear("what color is the sky in the picture").unwrap();
    assert_eq!(finish(None), ["says Blue.", "end Done"]);
    // A reply that never depends on the screen is learned. The same words then run it at once.
    for _ in 0..2 {
        let asked = Instant::now();
        app.hear("play the music").unwrap();
        assert_eq!(finish(None), ["key playpause", "end Done"]);
        println!("play the music took {:?}", asked.elapsed());
    }
    app.hear("I am talking to bob").unwrap();
    assert_eq!(finish(None), ["drop "]);

    // A yes covers the click it was asked for. A no ends the rest of the reply.
    app.hear("send it to mom").unwrap();
    assert_eq!(finish(Some(true)), ["asks Send this to Mom?", "click", "end Done"]);
    // Sending is what they asked for. Only money and erasing for good ever ask.
    app.hear("press send").unwrap();
    assert_eq!(finish(None), ["click", "type after", "end Done"]);

    // After a failed step nothing that depended on it runs.
    app.hear("something broken").unwrap();
    assert_eq!(finish(None), ["open Nothing", "error The last step failed. Completion is unverified."]);
    app.hear("clean the cloud").unwrap();
    assert_eq!(finish(None), ["error The last step failed. Completion is unverified."], "A forbidden command is never even offered");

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

    // Stop ends the work at once and the same session goes on.
    app.hear("wait for me again").unwrap();
    while next()["verb"] != "click" {}
    let asked = Instant::now();
    app.hear("stop").unwrap();
    assert_eq!(finish(None), ["end Stopped"]);
    assert!(asked.elapsed() < Duration::from_millis(300), "{:?}", asked.elapsed());
    app.hear("what is the capital of Japan").unwrap();
    assert_eq!(finish(None), ["says Tokyo.", "end Done"]);

    // A step only the person may do waits for them.
    app.hear("sign in to my bank").unwrap();
    while next()["kind"] != "waiting" {}
    app.hear("okay I did it").unwrap();
    assert_eq!(finish(None), ["end Done"]);
    assert_eq!(finish(None), ["end Done"]);

    // A reminder comes back by itself, once. A repeating one stays saved.
    app.hear("remind me in a second").unwrap();
    assert_eq!(finish(None), ["end Done"]);
    assert_eq!(finish(None), ["says Time to drink water.", "end Done"]);
    let saved: Vec<Value> = serde_json::from_slice(&fs::read(home.join("later.json")).unwrap()).unwrap();
    assert!(saved.len() == 1 && saved[0]["words"] == "stretch" && saved[0]["every"] == 600);

    // Spoken passwords go nowhere.
    app.hear("my password is hunter two").unwrap();
    let log = fs::read_to_string(bin.join("claude.log")).unwrap();
    assert!(!log.contains("hunter"));
    let messages: Vec<Value> = log.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let primed = messages.iter().filter(|m| m["text"].as_str().unwrap().contains("Get ready")).count();
    let requests = messages.iter().filter(|m| m["text"].as_str().unwrap().starts_with("New request")).count();
    assert!(primed <= 8 && requests > 18, "Sessions are kept and reused, {primed} started for {requests} requests");
    let pictures: Vec<&Value> = messages.iter().filter(|m| m["picture"] == true).collect();
    assert!(pictures.len() == 1 && pictures[0]["text"].as_str().unwrap().contains("what color"), "{pictures:?}");
    let work: Vec<&str> = messages.iter().map(|m| m["text"].as_str().unwrap()).filter(|t| !t.contains("Get ready")).collect();
    assert!(work.iter().all(|t| t.contains("button \"Send\" 900 900")));
    let side = work.iter().find(|t| t.lines().next().unwrap().contains("check my gmail")).unwrap();
    assert!(side.contains("Other tasks running at the same time") && side.contains("open youtube"), "{side}");
    assert_eq!(work.iter().filter(|t| t.contains("play the music")).count(), 1, "Learned once, then run without the model");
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
    assert_eq!(finish(None), ["error Several controls match. Say show numbers."]);
    app.hear("click button rep").unwrap();
    assert_eq!(finish(None), ["error No exact control match. Say show numbers."]);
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
    fs::remove_dir_all(home).unwrap();
}

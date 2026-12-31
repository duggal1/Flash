#![cfg(feature = "native")]
//! Signed-in planner with an isolated simulated host.
#[path = "../examples/support/mod.rs"]
mod support;

use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

static SERIAL: Mutex<()> = Mutex::new(());
use flash_engine::{
    brain::{Brain, CODEX, FORM},
    script::Step,
};
use std::{sync::Arc, time::Instant};

#[test]
#[ignore = "uses signed-in Terra with synthetic screen text"]
fn guide_and_follow_up_share_work() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let app = Arc::new(Brain::default());
    app.configure(CODEX, "Be concise and direct.").unwrap();
    let ask = |message: &str| {
        let started = Instant::now();
        let mut session = app.mind();
        let mut reply = String::new();
        assert!(app
            .ask(
                &mut session,
                &format!("{message}{FORM}"),
                None,
                &|| false,
                &mut |s| reply.push_str(s)
            )
            .unwrap());
        println!("{} ms: {reply}", started.elapsed().as_millis());
        let steps = reply
            .lines()
            .filter_map(Step::parse)
            .collect::<Result<Vec<_>>>()
            .unwrap();
        app.release(session);
        steps
    };
    const SCREEN: &str = r#"New request, number 1: I want you to do all five easy tasks and get them all done. Check them off yourself.
No other Flash tasks are running.
Flash Guide, Hands-free with Flash
On screen:
heading "Easy" 90 12
text "1 Check my calendar, unread emails and Slack mentions. Brief me on today's priorities." 250 100
text "2 Find the article I read about local speech recognition on Apple Silicon and open it." 250 200
text "3 Organize desktop screenshots and documents. Leave Flash files alone." 250 300
text "4 Draft a reply in the last project email that Wednesday works. Leave it unsent." 250 400
text "5 Open the Flash project, start its dev server, open docs and arrange the windows." 250 500"#;
    let cold = ask(SCREEN);
    let warm = ask(&SCREEN.replacen("number 1:", "number 2:", 1));
    let follow = ask("New request, number 3: Please continue the work and do the coding setup first instead.\nFor a follow-up, keep the existing task. Progress alone: report its current state without restarting it. For a correction or continuation write steer N TEXT then done, never open the same work again. stop N ends that task. To stop everything, stop each listed task.\nOther tasks running at the same time, each in its own window. They do their own work, never do it for them:\n17 \"Do all five easy tasks\" \n1 Calendar — verified\n2 Article — PENDING\n3 Desktop — PENDING\n4 Draft — PENDING\n5 Coding setup — PENDING\nFlash Guide, Hands-free with Flash");
    let paused = ask("New request, number 4: Please finish that last draft.\nUnfinished 17: Do all five easy tasks\n1 Calendar — checked\n2 Article — opened\n3 Desktop — sorted\n4 Draft — PENDING\n5 Coding setup — running\nIf continuing this request write only steer 17 TEXT with their full new instructions.\nNo other Flash tasks are running.\nFlash Guide, Hands-free with Flash");
    assert_eq!(paused.len(), 1);
    assert_eq!(paused[0].verb, "steer");
    assert_eq!(paused[0].at, [17.]);
    assert!(paused[0].text.to_lowercase().contains("draft"));
    for steps in [cold, warm] {
        assert_eq!(steps.iter().filter(|s| s.verb == "item").count(), 5);
        assert!(!steps.iter().any(|s| matches!(s.verb, "task" | "verified")));
    }
    assert!(follow
        .iter()
        .any(|s| s.verb == "steer" && s.at == [17.] && s.text.to_lowercase().contains("coding")));
    assert!(follow
        .iter()
        .all(|s| matches!(s.verb, "steer" | "done" | "say" | "talk")));
}

const ACTIONS: [&str; 5] = [
    "Enable captions",
    "Show timer",
    "Mute alerts",
    "Hide tips",
    "Use large text",
];

struct Panel {
    events: mpsc::Sender<Value>,
    hits: Mutex<[usize; 5]>,
}
impl Host for Panel {
    fn emit(&self, v: Value) {
        let _ = self.events.send(v);
    }
    fn pcm(&self, _: &[f32]) -> f64 {
        0.
    }
    fn native(&self, c: Value) -> Result<Value> {
        match c["cmd"].as_str() {
            Some("read" | "read_window") => {
                let mut items = vec!["heading \"Easy tasks\" 120 40".to_owned()];
                let mut controls = Vec::new();
                let hits = self.hits.lock().unwrap();
                for (i, label) in ACTIONS.iter().enumerate() {
                    let y = 100 + i * 70;
                    if hits[i] > 0 {
                        items.push(format!("text \"{label} completed\" 120 {y}"));
                    } else {
                        items.push(format!("button \"{label}\" 120 {y}"));
                        controls.push(json!({"label":label,"x":120,"y":y,"key":i.to_string(),"role":"AXButton"}));
                    }
                }
                Ok(
                    json!({"app":"Workshop","title":"Checklist","items":items,"controls":controls,"complete":true,"pid":10,"window":22}),
                )
            }
            Some("press") => {
                let i = c["key"].as_str().unwrap().parse::<usize>().unwrap();
                self.hits.lock().unwrap()[i] += 1;
                println!("Pressed {}", ACTIONS[i]);
                Ok(json!({"note":"Pressed"}))
            }
            Some("permissions") => Ok(json!({"access":true,"screen":false})),
            Some("look" | "motion" | "reaction") => Ok(json!({})),
            Some("act") => Err("No raw input in this fixture".into()),
            _ => Ok(json!(true)),
        }
    }
}

#[test]
#[ignore = "uses signed-in Terra and a simulated five-step desktop"]
fn five_results_without_repetition() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("flash-checklist-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    support::isolate(&dir);
    let (tx, rx) = mpsc::channel();
    let desk = Arc::new(Panel {
        events: tx,
        hits: Mutex::new([0; 5]),
    });
    let app = Runtime::new(desk.clone(), dir.clone());
    app.configure(CODEX.into(), "Be concise.".into(), false)
        .unwrap();
    app.settings("zoey", 70, false).unwrap();
    app.warm();
    support::check_warmup(|wait| rx.recv_timeout(wait));
    let start = Instant::now();
    app.hear("Do all five easy tasks in this checklist. Verify each one.")
        .unwrap();
    let mut began = 0;
    loop {
        let event = rx
            .recv_timeout(Duration::from_secs(70).saturating_sub(start.elapsed()))
            .unwrap();
        match event["kind"].as_str() {
            Some("begin") => began += 1,
            Some("step" | "delta") => println!("{}", event["value"]),
            Some("end" | "error" | "drop") => {
                println!(
                    "Finished in {:?} with {:?}",
                    start.elapsed(),
                    *desk.hits.lock().unwrap()
                );
                assert_eq!(event["value"], "Done");
                assert_eq!(*desk.hits.lock().unwrap(), [1; 5]);
                assert_eq!(began, 1);
                break;
            }
            _ => {}
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "uses signed-in Terra, no native calls"]
fn permission_requests_hand_off_directly() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let app = Arc::new(Brain::default());
    app.configure(CODEX, "Be concise and direct.").unwrap();
    let disk = "Flash doesn't even have full disk access. Give it that, please";
    for (n, (goal, expected)) in [
        (disk, "disk"),
        (disk, "disk"),
        (
            "Give Flash every permission on this Mac including full disk access",
            "permissions",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let start = Instant::now();
        let mut session = app.mind();
        let mut reply = String::new();
        let prompt=format!("New request, number {}: {goal}\nNo other Flash tasks are running.\nSystem Settings, Full Disk Access\nOn screen:\nbutton \"Add\" 441 620\ncheckbox \"Calendar\" 710 320{FORM}", n+1);
        assert!(app
            .ask(&mut session, &prompt, None, &|| false, &mut |s| reply
                .push_str(s))
            .unwrap());
        println!("{} ms: {reply}", start.elapsed().as_millis());
        app.release(session);
        assert_eq!(reply.trim(), format!("flash {expected}"));
    }
}

#[test]
#[ignore = "uses signed-in Terra, no native calls"]
fn an_open_permission_pane_does_not_request_access() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let app = Arc::new(Brain::default());
    app.configure(CODEX, "Be concise and direct.").unwrap();
    for (i, words) in ["Next red way to go, or", "Ismay", "Yes", "Open Calendar"]
        .into_iter()
        .enumerate()
    {
        let mut session = app.mind();
        let mut reply = String::new();
        let prompt=format!("New request, number {}: {words}\nWhat you did together lately, newest last:\n- Earlier | Give Flash full disk access | macOS needs your approval. Turn on Flash in Full Disk Access.\nAct on their current request. Use context to resolve references, never to invent a request from noise. Ignore unintelligible fragments or background speech. Continue the latest related unfinished work. A past permission message is never unfinished work.\nNo other Flash tasks are running.\nIn front: System Settings, \"Full Disk Access\".\nOn screen:\ntext \"Full Disk Access\" 671 131\nbutton \"Add\" 441 620\ncheckbox \"Calendar\" 710 320{FORM}",i+1);
        assert!(app
            .ask(&mut session, &prompt, None, &|| false, &mut |s| reply
                .push_str(s))
            .unwrap());
        println!("{i} {reply}");
        app.release(session);
        let steps = reply
            .lines()
            .filter_map(Step::parse)
            .collect::<Result<Vec<_>>>()
            .unwrap();
        assert!(!steps.is_empty());
        if i < 3 {
            assert!(steps
                .iter()
                .all(|s| matches!(s.verb, "ignore" | "talk" | "done")));
            assert!(!reply.to_lowercase().contains("disk access"));
        } else {
            assert!(steps
                .iter()
                .any(|s| s.verb == "open" && s.text == "Calendar"));
        }
    }
}

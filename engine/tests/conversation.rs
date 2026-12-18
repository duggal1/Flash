#![cfg(feature = "native")]
//! Opt-in live provider test. No microphone, screen, desktop actions or audio playback.
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

struct Silent(mpsc::Sender<Value>);

impl Host for Silent {
    fn emit(&self, event: Value) {
        let _ = self.0.send(event);
    }
    fn native(&self, c: Value) -> Result<Value> {
        match c["cmd"].as_str() {
            Some("permissions") => Ok(json!({"access":true,"screen":false})),
            Some("read") => Ok(json!({"app":"Fixture","items":[],"controls":[]})),
            Some("working" | "silence" | "hide") => Ok(json!(true)),
            _ => {
                self.emit(json!({"kind":"unexpected","value":c["cmd"]}));
                Err("Desktop unavailable".into())
            }
        }
    }
    fn pcm(&self, samples: &[f32]) -> f64 {
        if samples.iter().any(|v| v.is_finite() && v.abs() > 0.001) {
            self.emit(json!({"kind":"pcm","value":samples.len()}));
        }
        0.
    }
}

#[test]
#[ignore = "uses signed-in Claude and a disposable FLASH_MODELS directory containing only speak/"]
fn conversational_follow_up_is_voiced() {
    let root = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    assert!(root.starts_with(std::env::temp_dir()) && root.join("speak/phonon-31m").is_dir());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
    std::fs::write(root.join("memory.txt"), "").unwrap();
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Silent(tx)), root);
    app.configure("haiku".into(), "Answer in English.".into(), false)
        .unwrap();
    app.start_voice("speak".into());
    loop {
        let event = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        if event["kind"] == "speak" {
            assert!(event["value"]["error"].is_null(), "{event}");
            if event["value"]["ready"] == true {
                break;
            }
        }
    }
    for (request, expected) in [
        ("What is the capital of Japan? Just the city name.", "tokyo"),
        (
            "Which country is that city in? Just the country name.",
            "japan",
        ),
    ] {
        app.hear(request).unwrap();
        let start = Instant::now();
        let mut reply = String::new();
        let mut end = false;
        let mut audio = 0;
        while !end || audio == 0 {
            let event = rx
                .recv_timeout(Duration::from_secs(40).saturating_sub(start.elapsed()))
                .unwrap();
            match event["kind"].as_str() {
                Some("delta") => reply.push_str(event["value"].as_str().unwrap()),
                Some("end") => end = true,
                Some("pcm") => {
                    assert!(!reply.is_empty(), "Extra speech before model reply");
                    if audio == 0 {
                        println!("first PCM {} ms", start.elapsed().as_millis());
                    }
                    audio += event["value"].as_u64().unwrap();
                }
                Some("unexpected" | "error" | "drop" | "audio") => panic!("{event}"),
                _ => {}
            }
        }
        assert!(reply.to_lowercase().contains(expected), "{reply}");
        println!("{reply} non-silent samples received: {audio}");
        while let Ok(event) = rx.recv_timeout(Duration::from_millis(500)) {
            assert!(
                matches!(event["kind"].as_str(), Some("pcm" | "timing")),
                "{event}"
            );
        }
    }
}

#[test]
#[ignore = "uses signed-in Haiku for five parallel requests, without desktop access"]
fn five_live_requests_keep_their_own_results() {
    use std::collections::HashMap;
    let root = std::env::temp_dir().join(format!("flash-five-live-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(Arc::new(Silent(tx)), root);
    app.configure(
        "haiku".into(),
        "Give only the city name in English.".into(),
        false,
    )
    .unwrap();
    let start = Instant::now();
    let cities = [
        ("Japan", "tokyo"),
        ("France", "paris"),
        ("Italy", "rome"),
        ("Germany", "berlin"),
        ("Spain", "madrid"),
    ];
    let goals = cities.map(|(country, _)| format!("Find the capital of {country}"));
    let request = goals.join(", ");
    app.hear(&request).unwrap();
    let mut parent = None;
    let mut replies = HashMap::<u64, (String, String)>::new();
    let mut completed = 0;
    loop {
        let event = rx
            .recv_timeout(Duration::from_secs(35).saturating_sub(start.elapsed()))
            .unwrap();
        let id = event["id"].as_u64().unwrap_or_default();
        match event["kind"].as_str() {
            Some("begin") => {
                let goal = event["value"]["goal"].as_str().unwrap().to_owned();
                if event["value"]["parent"].is_null() {
                    assert_eq!(goal, request);
                    assert!(parent.replace(id).is_none());
                    continue;
                }
                assert_eq!(event["value"]["parent"].as_u64(), parent);
                assert!(goals.contains(&goal));
                assert!(replies.insert(id, (goal, String::new())).is_none());
                if replies.len() == 5 {
                    println!("All started in {:?}", start.elapsed());
                }
            }
            Some("delta") => replies
                .get_mut(&id)
                .unwrap()
                .1
                .push_str(event["value"].as_str().unwrap()),
            Some("end") => {
                assert_eq!(event["value"], "Done");
                if Some(id) == parent {
                    assert_eq!(completed, cities.len(), "the parent ended before its children");
                    break;
                }
                let (goal, reply) = &replies[&id];
                let (_, city) = cities
                    .iter()
                    .find(|(country, _)| goal.ends_with(country))
                    .unwrap();
                println!("{goal} answered at {:?}: {reply}", start.elapsed());
                assert!(reply.to_lowercase().contains(city));
                completed += 1;
            }
            Some("error" | "unexpected" | "drop" | "waiting") => panic!("{event}"),
            _ => {}
        }
    }
    for goal in goals {
        assert!(replies.values().any(|(g, _)| g == &goal));
    }
}

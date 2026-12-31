//! Headless driver for real review requests. No desktop, clipboard, recordings or real shell.
use flash_engine::runtime::{Host, Runtime};
use flash_engine::Result;
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::{mpsc, Arc},
    time::Instant,
};
#[path = "review/decide.rs"]
mod decide;
#[path = "review/speech.rs"]
mod speech;
#[allow(dead_code)]
mod support;

struct TestHost {
    models: mpsc::Sender<Result<()>>,
    project: PathBuf,
    start: Instant,
}
impl Host for TestHost {
    fn emit(&self, mut data: Value) {
        if matches!(data["kind"].as_str(), Some("listen" | "speak")) {
            if data["value"]["ready"] == true {
                let _ = self.models.send(Ok(()));
            } else if let Some(e) = data["value"]["error"].as_str() {
                let _ = self.models.send(Err(e.to_owned()));
            } else {
                return;
            }
        }
        data["ms"] = json!(self.start.elapsed().as_millis() as u64);
        report(data)
    }
    fn native(&self, c: Value) -> Result<Value> {
        match c["cmd"].as_str() {
            Some("mic") if std::env::var_os("FLASH_REVIEW_SPEECH").is_some() => {
                Ok(json!({"echo":true}))
            }
            Some("choose") => Ok(json!(self.project)),
            Some("halt" | "silence" | "hide" | "working") => Ok(json!(true)),
            _ => {
                report(json!({"kind":"forbidden","value":c["cmd"]}));
                Err("No desktop access in review.".into())
            }
        }
    }
    fn pcm(&self, _: &[f32]) -> f64 {
        0.0
    }
}
fn report(data: Value) {
    let mut out = io::stdout().lock();
    writeln!(out, "{data}").unwrap();
    out.flush().unwrap();
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--decide" {
        return decide::compare(&args[2]);
    }
    let [_, folder, root, mode] = args.as_slice() else {
        return Err("review PROJECT EMPTY_TEST_HOME warm|cold".into());
    };
    let root = PathBuf::from(root)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !matches!(mode.as_str(), "warm" | "cold") {
        return Err("Expected warm or cold".into());
    }
    support::isolate(&root);
    let (tx, rx) = mpsc::channel();
    let host = Arc::new(TestHost {
        models: tx,
        project: PathBuf::from(folder),
        start: Instant::now(),
    });
    let app = Runtime::new(host.clone(), root.clone());
    app.choose()?;
    app.configure(
        std::env::var("FLASH_PLANNER").unwrap_or_else(|_| app.planner().into()),
        String::new(),
        false,
    )?;
    let mut voice = speech::Source::new(&app, &root, rx)?;
    let mut registered = mode == "warm";
    if registered {
        app.open_review(true)?;
    }
    host.emit(json!({"kind":"ready","model":app.planner(),"mode":mode}));
    for line in io::stdin()
        .lock()
        .lines()
        .map_while(std::result::Result::ok)
    {
        let command: Value = serde_json::from_str(&line).map_err(|_| "Invalid test request")?;
        let value = match command["op"].as_str() {
            Some("quit") => break,
            Some("snapshot") => app.review_snapshot()?,
            Some("stop") => {
                app.stop(command["task"].as_u64());
                json!(true)
            }
            Some("close") => {
                app.close_review();
                registered = false;
                json!(true)
            }
            Some("request") => {
                if !registered {
                    app.open_review(mode == "warm")?;
                    registered = true;
                }
                let request = command["request"].as_str().ok_or("Missing request")?;
                match voice.as_mut() {
                    Some(source) => source.speak(&app, &host, request)?,
                    None => app.hear(request)?,
                }
                json!(true)
            }
            _ => return Err("Unknown driver operation".into()),
        };
        host.emit(json!({"kind":"accepted","n":command["n"],"value":value}));
    }
    app.close_review();
    Ok(())
}

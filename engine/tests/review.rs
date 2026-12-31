#![cfg(all(feature = "native", target_os = "macos"))]
//! Validate the planner boundary with a disposable CLI. Rehearsal and requests
//! are identified by turn number alone. No desktop action can ever succeed here.
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

struct Isolated {
    project: PathBuf,
    output: mpsc::Sender<Value>,
}
impl Host for Isolated {
    fn emit(&self, value: Value) {
        self.output.send(value).ok();
    }
    fn native(&self, c: Value) -> Result<Value> {
        match c["cmd"].as_str() {
            Some("choose") => Ok(json!(self.project)),
            Some("working" | "silence" | "halt" | "hide") => Ok(json!(true)),
            _ => {
                self.emit(json!({"kind":"desktop","value":c}));
                Err("Unexpected desktop action".into())
            }
        }
    }
    fn pcm(&self, _: &[f32]) -> f64 {
        0.
    }
}

const SERVER: &str = r#"#!/usr/bin/python3
import json,os,pathlib,sys,time
home=pathlib.Path.home()
def emit(msg): print(json.dumps(msg),flush=True)
assert sys.argv[1]=='app-server'
assert all(flag in sys.argv for flag in ['multi_agent','shell_tool','unified_exec','apps','hooks','plugins'])
assert not any(k.startswith(('OPENAI','ANTHROPIC','CODEX')) for k in os.environ)
for line in sys.stdin:
 msg=json.loads(line); p=msg.get('params',{})
 if msg['method']=='thread/start':
    assert p['model']=='gpt-6.1-terra' and p['serviceTier']=='fast'
    assert p['config']['web_search']=='disabled' and p['sandbox']=='read-only'
    assert 'isolated software review' in p['baseInstructions']
    emit({'id':'thread','result':{'thread':{'id':'only'},'model':'gpt-6.1-terra','reasoningEffort':'low','serviceTier':'priority'}})
 if msg['method']=='turn/start':
    assert p['effort']=='low' and p['serviceTier']=='fast'
    assert len(p['input'])==1 and p['input'][0]['type']=='text'
    text=p['input'][0]['text']
    assert not any(w in text for w in ['DESKTOP_SECRET','EXPECTED_SECRET','NOTES_SECRET','hidden-password','SCRIPT_SECRET','hidden-value'])
    packet=json.loads(text)
    if not packet['available']:
       answer='{"op":"status"}'
    else:
       n=len(list(home.glob('call-*')))
       (home/f'call-{n}').write_text(text)
       emit({'method':'turn/started','params':{'turn':{'id':str(n)}}})
       if n==4:
          (home/'sleeping').touch()
          continue
       answer=['{"op":"run","checks":["local/private"]}', '{"op":"status"}', '{"op":"run","checks":["local/private"],"shell":"ls"}','open Safari\nrun whoami\ndone','', '{"op":"status"}'][n]
    emit({'method':'item/agentMessage/delta','params':{'delta':answer}})
    emit({'method':'turn/completed','params':{'turn':{'status':'completed'}}})
 if msg['method']=='turn/interrupt':
    (home/'interrupted').touch()
    emit({'method':'turn/completed','params':{'turn':{'status':'interrupted'}}})
"#;

#[test]
#[ignore = "requires npm run review:build, Node and Chrome"]
fn scoped_review_handles_stop_restart_and_malformed_replies() {
    let root = std::env::temp_dir().join(format!("flash-review-test-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let project = root.join("project");
    fs::create_dir(&project).unwrap();
    let executable = root.join(".local/bin/codex");
    fs::create_dir_all(executable.parent().unwrap()).unwrap();
    fs::write(&executable, SERVER).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    let node = std::process::Command::new("node")
        .args(["-p", "process.execPath"])
        .output()
        .unwrap();
    let path = root.join(".nvm/versions/node/test/bin/node");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(String::from_utf8(node.stdout).unwrap().trim(), path).unwrap();
    std::env::set_var("HOME", &root);
    std::env::set_var("FLASH_REX", "/usr/bin/false");
    std::env::set_var("FLASH_SHELL", root.join("disabled-shell"));
    std::env::set_var("FLASH_TRACE", root.join("trace"));
    fs::write(root.join("memory.txt"), "NOTES_SECRET").unwrap();
    fs::write(project.join("index.html"), "<p>SCRIPT_SECRET</p><input>").unwrap();
    let (tx, rx) = mpsc::channel();
    let app = Runtime::new(
        Arc::new(Isolated {
            project: project.clone(),
            output: tx,
        }),
        root.clone(),
    );
    app.configure("gpt-6.1-terra".into(), "DESKTOP_SECRET".into(), false)
        .unwrap();
    app.choose().unwrap();
    assert!(app.open_review(false).is_err());
    assert!(!app.reviewing());
    let manifest = json!({"version":1,"project":"test","sites":[{"id":"local","profile":"isolated","directory":".","fixture":"sample","files":["index.html"]}],
        "checks":[{"id":"private","title":"Form","goal":"Check the example form.",
        "steps":[{"op":"open","path":"/"},{"op":"fill","selector":"input","value":"hidden-value"}],
        "expect":[{"kind":"value","selector":"input","label":"Contents","equals":"EXPECTED_SECRET"}]}]});
    fs::write(project.join("flash.review.json"), manifest.to_string()).unwrap();
    app.open_review(true).unwrap();
    assert!(app.reviewing());
    assert!(app.choose().is_err());
    let end = || {
        let mut seen = Vec::new();
        loop {
            let e = rx.recv_timeout(Duration::from_secs(15)).unwrap();
            assert_ne!(e["kind"], "desktop", "{e}");
            let done = matches!(e["kind"].as_str(), Some("end" | "error"));
            seen.push(e);
            if done {
                return seen;
            }
        }
    };
    app.hear("Try the test form.").unwrap();
    let first = end();
    assert_eq!(first.last().unwrap()["value"], "Issues found");
    assert!(first
        .iter()
        .any(|e| e["kind"] == "review_result" && e["value"]["rows"][0]["outcome"] == "failed"));
    assert!(!json!(first).to_string().contains("EXPECTED_SECRET"));
    app.review_text("Where are we?").unwrap();
    assert!(end()
        .iter()
        .any(|e| e["kind"] == "delta" && e["value"].as_str().unwrap().contains("failed")));
    for _ in 0..2 {
        app.review_text("Repeat it").unwrap();
        assert_eq!(end().last().unwrap()["kind"], "error");
        assert_eq!(app.review_snapshot().unwrap()["checks"][0]["version"], 1);
    }
    app.review_text("Take a look").unwrap();
    let wait = Instant::now();
    while !root.join("sleeping").exists() {
        assert!(wait.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(10));
    }
    let stop = Instant::now();
    app.stop(None);
    assert_eq!(end().last().unwrap()["value"], "Stopped");
    assert!(stop.elapsed() < Duration::from_secs(1));
    assert!(root.join("interrupted").exists());
    app.close_review();
    assert!(!app.reviewing());
    assert!(app.review_text("This must be rejected.").is_err());
    app.open_review(true).unwrap();
    app.review_text("Did it pass?").unwrap();
    assert!(end()
        .iter()
        .any(|e| e["kind"] == "review_result" && e["value"]["rows"][0]["version"] == 1));
    app.close_review();
    flash_engine::trace::stop();
    let log = fs::read_to_string(root.join("trace/events.jsonl")).unwrap();
    assert!(!log.contains("Try the test form.") && !log.contains("EXPECTED_SECRET"));
    assert!(!log.contains("review_result"));
    assert!(!root.join("journal.txt").exists());
    fs::remove_dir_all(&root).unwrap();
}

//! The isolated browser has one stdin writer and one multiplexed response reader.
//! It never receives a desktop host, planner credentials, or a shell command.
use crate::Result;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

type Pending = Arc<Mutex<HashMap<u64, Sender<Value>>>>;
pub(super) struct Worker {
    child: Mutex<Child>,
    input: Mutex<(Option<ChildStdin>, u64)>,
    pending: Pending,
    disconnected: Arc<AtomicBool>,
}

fn paths() -> Result<(PathBuf, PathBuf)> {
    let binary = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|e| e.to_string())?;
    let packaged = binary.parent().filter(|p| p.ends_with("Contents/MacOS"));
    let script = match packaged {
        Some(p) => p.join("../Resources/review/worker.js"),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../review/dist/worker.js"),
    };
    if !script.is_file() {
        return Err("Build the Flash review worker first.".into());
    }
    let mut nodes: Vec<_> = ["/opt/homebrew/bin/node", "/usr/local/bin/node"]
        .iter()
        .map(PathBuf::from)
        .collect();
    if let Some(home) = std::env::var_os("HOME") {
        let versions = PathBuf::from(home).join(".nvm/versions/node");
        if let Ok(dirs) = std::fs::read_dir(versions) {
            nodes.extend(dirs.flatten().map(|d| d.path().join("bin/node")));
        }
    }
    let node = nodes
        .into_iter()
        .find(|p| {
            p.is_file()
                && Command::new(p)
                    .arg("--version")
                    .env_clear()
                    .output()
                    .ok()
                    .and_then(|o| String::from_utf8(o.stdout).ok())
                    .and_then(|v| v.strip_prefix('v')?.split('.').next()?.parse::<u32>().ok())
                    .is_some_and(|n| n >= 22)
        })
        .ok_or("Review requires Node.js 22 or newer.")?;
    Ok((node, script))
}

impl Worker {
    pub(super) fn launch(root: &Path, project: &Path) -> Result<Self> {
        let (node, script) = paths()?;
        let mut command = Command::new(node);
        command
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", root)
            .args([script.as_path(), root, project])
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(tmp) = std::env::var_os("TMPDIR") {
            command.env("TMPDIR", tmp);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("Cannot open the review worker. {e}"))?;
        let input = child.stdin.take().ok_or("Review input closed.")?;
        let output = child.stdout.take().ok_or("Review output closed.")?;
        let pending: Pending = Arc::default();
        let waiting = pending.clone();
        let disconnected = Arc::new(AtomicBool::new(false));
        let closed = disconnected.clone();
        thread::spawn(move || {
            let mut failure = "Review worker closed. No work was replayed.".to_owned();
            for line in BufReader::new(output)
                .lines()
                .map_while(std::result::Result::ok)
            {
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    break;
                };
                let Some(id) = v["id"].as_u64().or_else(|| v["task"].as_u64()) else {
                    if let Some(e) = v["error"].as_str() {
                        failure = e.to_owned();
                    }
                    break;
                };
                let mut queue = waiting.lock().unwrap();
                if let Some(tx) = queue.get(&id) {
                    let done = v["event"].is_null();
                    let _ = tx.send(v);
                    if done {
                        queue.remove(&id);
                    }
                }
            }
            closed.store(true, Ordering::Release);
            for (_, tx) in waiting.lock().unwrap().drain() {
                let _ = tx.send(json!({"error":failure}));
            }
        });
        Ok(Self {
            child: Mutex::new(child),
            input: Mutex::new((Some(input), 0)),
            pending,
            disconnected,
        })
    }

    fn send(
        &self,
        task: u64,
        op: &str,
        decision: Option<&Value>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(u64, Receiver<Value>)> {
        let (tx, rx) = mpsc::channel();
        let mut writer = self.input.lock().unwrap();
        writer.1 += 1;
        // Executions reserve the task ID so progress can arrive before the final response.
        let id = if op == "execute" {
            task
        } else {
            (1u64 << 48) + writer.1
        };
        let mut packet = json!({"id":id,"task":task,"op":op});
        if let Some(d) = decision {
            packet["decision"] = d.clone();
        }
        let input = writer.0.as_mut().ok_or("Review is closed.")?;
        {
            let mut pending = self.pending.lock().unwrap();
            if cancelled() {
                return Err("Stopped".into());
            }
            if self.disconnected.load(Ordering::Acquire) {
                return Err(
                    "Review worker closed. Reopen the review to read saved results.".into(),
                );
            }
            pending.insert(id, tx);
        }
        if writeln!(input, "{packet}").is_err() {
            self.pending.lock().unwrap().remove(&id);
            return Err("The review worker is unavailable.".into());
        }
        Ok((id, rx))
    }

    pub(super) fn cancel(&self, task: u64) {
        self.notify(task, "cancel");
    }
    pub(super) fn notify(&self, task: u64, op: &str) {
        if let Ok((id, _)) = self.send(task, op, None, &|| false) {
            self.pending.lock().unwrap().remove(&id);
        }
    }
    pub(super) fn call(&self, op: &str) -> Result<Value> {
        self.wait(0, op, None, &|| false, |_| {})
    }
    pub(super) fn wait(
        &self,
        task: u64,
        op: &str,
        decision: Option<&Value>,
        cancelled: &dyn Fn() -> bool,
        mut event: impl FnMut(Value),
    ) -> Result<Value> {
        if cancelled() {
            return Err("Stopped".into());
        }
        let (id, rx) = self.send(task, op, decision, cancelled)?;
        let start = Instant::now();
        let max = Duration::from_secs(if op == "execute" {
            85
        } else if op == "ready" {
            18
        } else {
            5
        });
        loop {
            if cancelled() || start.elapsed() >= max {
                self.pending.lock().unwrap().remove(&id);
                if op == "execute" {
                    self.cancel(task);
                }
                return Err(if cancelled() {
                    "Stopped"
                } else {
                    "Review timed out without verified evidence."
                }
                .into());
            }
            match rx.recv_timeout(Duration::from_millis(15)) {
                Ok(v) if v["event"].is_string() => event(v),
                Ok(mut v) => {
                    return match v["error"].as_str() {
                        Some(error) => Err(error.into()),
                        None => Ok(v["value"].take()),
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err("Review worker closed.".into()),
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.input.lock().unwrap().0.take();
        let mut child = self.child.lock().unwrap();
        let at = Instant::now();
        while at.elapsed() < Duration::from_secs(3) {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

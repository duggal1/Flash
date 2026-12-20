//! Shell commands, with everything the person's own Terminal may do. The planner asks first only
//! before something is erased for good or money is spent.
use super::*;
use std::{
    io::Read,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
};

impl Runtime {
    /// The command's output, cut to what a model needs.
    pub(super) fn shell(&self, command: &str, cancelled: &dyn Fn() -> bool) -> Result<String> {
        self.shell_up_to(command, 4000, cancelled)
    }
    pub(super) fn shell_up_to(&self, command: &str, most: usize, cancelled: &dyn Fn() -> bool) -> Result<String> {
        if command.contains('\0') || command.len() > 16_000 {
            return Err("That command can't run.".into());
        }
        let real = std::env::var("HOME").map_err(|e| e.to_string())?;
        // Examples point this at a throwaway folder.
        let home = std::env::var("FLASH_SHELL_HOME").unwrap_or(real);
        let mut cmd = if let Ok(pretend) = std::env::var("FLASH_SHELL") {
            // Headless runs give a program that never touches the real Mac.
            Command::new(pretend)
        } else {
            Command::new("/bin/zsh")
        };
        let mut child = cmd
            .args(["-fc", command])
            .env_clear()
            .env("HOME", &home)
            .env("LANG", "en_US.UTF-8")
            .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin")
            .current_dir(&home)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|e| e.to_string())?;
        let (tx, rx) = mpsc::channel();
        let pipes: [Box<dyn Read + Send>; 2] =
            [Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
        for pipe in pipes {
            let tx = tx.clone();
            thread::spawn(move || {
                let mut text = Vec::new();
                let _ = pipe.take(200_000).read_to_end(&mut text);
                let _ = tx.send(String::from_utf8_lossy(&text).trim().to_owned());
            });
        }
        let limit = Duration::from_secs(60);
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break Some(status);
            }
            if cancelled() || started.elapsed() > limit {
                // The whole group, so nothing it started stays behind.
                let _ = Command::new("/bin/kill").args(["-9", "--", &format!("-{}", child.id())]).status();
                let _ = child.wait();
                break None;
            }
            thread::sleep(Duration::from_millis(4));
        };
        let Some(status) = status else {
            crate::trace::note("shell", json!({"command":command,"took":started.elapsed().as_millis() as u64,"failed":"stopped"}));
            return Err("The command was stopped.".into())
        };
        let output = [rx.recv_timeout(Duration::from_secs(1)), rx.recv_timeout(Duration::from_secs(1))]
            .into_iter()
            .flatten()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        // The planner reads the start of it. The recording keeps all of it.
        crate::trace::note("shell", json!({"command":command,"took":started.elapsed().as_millis() as u64,"code":status.code(),"output":output}));
        let mut text: String = output.chars().take(most).collect();
        if text.len() < output.len() {
            text += " ...";
        }
        match (status.success(), text.is_empty()) {
            (true, true) => Ok("worked, no output".into()),
            (true, false) => Ok(text),
            (false, true) => Err("the command failed".into()),
            // For these, 1 is an answer: the files differ, or nothing matched.
            (false, false) if status.code() == Some(1) && command.split_whitespace().next().is_some_and(|w| matches!(w, "diff" | "cmp" | "grep" | "comm")) => Ok(text),
            (false, false) => Err(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Nobody;
    impl Host for Nobody {
        fn emit(&self, _: Value) {}
        fn native(&self, _: Value) -> Result<Value> {
            Ok(json!(true))
        }
        fn pcm(&self, _: &[f32]) -> f64 {
            -1.
        }
    }
    fn run(command: &str) -> Result<String> {
        Runtime::new(Arc::new(Nobody), std::env::temp_dir()).shell(command, &|| false)
    }
    #[test]
    fn a_command_has_the_whole_mac() {
        assert_eq!(run("echo hello").unwrap(), "hello");
        assert!(run("osascript -e 'get volume settings'").unwrap().contains("output volume"));
        let file = std::env::temp_dir().join(format!("flash-shell-{}", std::process::id()));
        assert_eq!(run(&format!("touch '{0}' && rm '{0}'", file.display())).unwrap(), "worked, no output");
        assert!(run("exit 3").is_err());
    }
    #[test]
    fn a_stuck_command_ends_with_everything_it_started() {
        let app = Runtime::new(Arc::new(Nobody), std::env::temp_dir());
        let started = Instant::now();
        let stop = || started.elapsed() > Duration::from_millis(150);
        assert!(app.shell("sleep 37 & sleep 37", &stop).is_err());
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}

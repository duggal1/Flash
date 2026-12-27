//! Shared setup for the headless desktop examples.
use serde_json::Value;
use std::{env, path::Path, sync::mpsc, time::Duration};

pub fn isolate(home: &Path) {
    let home = home.canonicalize().expect("Create a disposable home first");
    assert!(home.is_dir() && home.parent().is_some());
    assert_ne!(
        Some(&home),
        env::var_os("HOME")
            .and_then(|p| Path::new(&p).canonicalize().ok())
            .as_ref()
    );
    let shell = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/cases/shell")
        .canonicalize()
        .expect("Missing test shell");
    assert!(shell.is_file());
    env::set_var("FLASH_SHELL", shell);
    env::set_var("FLASH_REX", "/usr/bin/false");
    env::set_var("FLASH_SHELL_HOME", home);
}

pub fn check_warmup(
    mut receive: impl FnMut(Duration) -> Result<Value, mpsc::RecvTimeoutError>,
) -> Value {
    loop {
        let event = receive(Duration::from_secs(90)).expect("the planner never got ready");
        if event["kind"] == "brain" {
            assert_eq!(
                event["value"]["ready"], true,
                "Planner warmup failed: {}",
                event["value"]["error"]
            );
            return event["value"].clone();
        }
    }
}

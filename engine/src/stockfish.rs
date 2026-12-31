//! Stockfish.js GPLv3 release from https://github.com/nmrugg/stockfish.js/tree/v19.0.2
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

const RELEASE: &str = "https://github.com/nmrugg/stockfish.js/releases/download/v19.0.2";
const FILES: [(&str, usize, &str); 2] = [
    (
        "stockfish-19-lite.cjs",
        33556,
        "c62ed7bfadfe35a86b2402dae866f5e172fd4cf6847f13a2b90e5ef69b992b68",
    ),
    (
        "stockfish-19-lite.wasm",
        1697617,
        "ddf06cdaf0b8e35c11b40530e44db96c2a99c9029c8d621dd9fca97e4872770c",
    ),
];

fn install(root: &Path) -> Option<PathBuf> {
    let dir = root.join("stockfish-19.0.2");
    fs::create_dir_all(&dir).ok()?;
    for (name, size, hash) in FILES {
        let target = dir.join(name);
        let valid = |b: &[u8]| b.len() == size && format!("{:x}", Sha256::digest(b)) == hash;
        if fs::symlink_metadata(&target).is_ok_and(|m| m.is_file() && m.len() == size as u64)
            && fs::read(&target).is_ok_and(|b| valid(&b))
        {
            continue;
        }
        // Force CommonJS even if the cache is under a type=module workspace.
        let asset = if name == FILES[0].0 {
            "stockfish-19-lite.js"
        } else {
            name
        };
        let out = Command::new("/usr/bin/curl")
            .args([
                "-q",
                "-fsSL",
                "--proto",
                "=https",
                "--max-time",
                "12",
                "--max-filesize",
                &size.to_string(),
                &format!("{RELEASE}/{asset}"),
            ])
            .output()
            .ok()?;
        if !out.status.success() || !valid(&out.stdout) {
            return None;
        }
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let temp = dir.join(format!(
            ".{name}.{}.{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = fs::File::create_new(&temp).ok()?;
        if file
            .write_all(&out.stdout)
            .and_then(|_| fs::rename(&temp, &target))
            .is_err()
        {
            let _ = fs::remove_file(temp);
            return None;
        }
    }
    dir.join(FILES[0].0).canonicalize().ok()
}

pub(super) fn command(root: &Path, cancelled: &dyn Fn() -> bool) -> Option<Command> {
    let node = [
        "/opt/homebrew/bin/node",
        "/usr/local/bin/node",
        "/usr/bin/node",
    ]
    .into_iter()
    .find(|p| Path::new(p).is_file())?;
    let root = root.to_owned();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(install(&root));
    });
    while !cancelled() {
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(Some(script)) => {
                let mut cmd = Command::new(node);
                cmd.arg(script)
                    .env_remove("NODE_OPTIONS")
                    .env_remove("NODE_PATH");
                return Some(cmd);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            _ => break,
        }
    }
    None
}

#[test]
#[ignore = "real Stockfish release download and local Node runtime"]
fn verified_engine_roundtrip() {
    use super::{uci::Search, Board, START};
    let root = std::env::temp_dir().join(format!("flash-stockfish-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("package.json"), br#"{"type":"module"}"#).unwrap();
    let script = install(&root).unwrap();
    let modified = || fs::metadata(&script).unwrap().modified().unwrap();
    let stamp = modified();
    let wasm = script.with_extension("wasm");
    fs::write(&wasm, vec![0; FILES[1].1]).unwrap();
    assert_eq!(install(&root).unwrap(), script);
    assert_eq!(modified(), stamp);
    assert_eq!(
        format!("{:x}", Sha256::digest(fs::read(wasm).unwrap())),
        FILES[1].2
    );
    let mut search = Search::start(&root, &|| false, &|label| eprintln!("{label}"));
    assert!(search.is_some());
    let mut board = Board::parse(START, true).unwrap();
    for _ in 0..20 {
        let m = Search::choose(&mut search, &board, &|| false).unwrap();
        assert!(board.legal().contains(&m));
        board = board.play(m);
    }
    assert!(Search::choose(&mut search, &board, &|| true).is_err());
    drop(search);
    fs::remove_dir_all(root).unwrap();
}

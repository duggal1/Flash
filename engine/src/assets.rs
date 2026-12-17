use crate::Result;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
#[derive(serde::Deserialize)]
struct Artifact {
    role: String,
    url: String,
    size: u64,
    sha256: String,
}
pub fn verify(path: &Path, size: u64, hash: &str) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    if !meta.is_file() || meta.len() != size {
        return false;
    }
    let Ok(mut source) = fs::File::open(path) else {
        return false;
    };
    let mut sha = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        match source.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => sha.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    format!("{:x}", sha.finalize()) == hash
}
pub fn install(root: &Path, role: &str, notify: impl Fn(u64, u64, bool)) -> Result<PathBuf> {
    let pins = match role {
        "listen" => include_str!("../nemotron.json"),
        "speak" => include_str!("../models.json"),
        _ => return Err("Unknown model role".into()),
    };
    install_group(root, role, pins, notify)
}

#[cfg(feature = "native")]
pub(crate) fn bootstrap(root: &Path, notify: impl Fn(u64, u64, bool)) -> Result<PathBuf> {
    install_group(root, "listen", include_str!("../models.json"), notify)
}

fn install_group(
    root: &Path,
    role: &str,
    pins: &str,
    notify: impl Fn(u64, u64, bool),
) -> Result<PathBuf> {
    let all: Vec<Artifact> = serde_json::from_str(pins).map_err(|e| e.to_string())?;
    let group: Vec<_> = all.iter().filter(|f| f.role == role).collect();
    let total = group.iter().map(|f| f.size).sum();
    let mut completed = 0;
    // Phonon has its own folder, so files from a retired voice are never mistaken for it.
    let folder = match role {
        "speak" => root.join("speak/phonon-31m"),
        _ => root.join(role),
    };
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    notify(0, total, false);
    for f in group {
        let name = f.url.rsplit('/').next().ok_or("Missing artifact name")?;
        let path = folder.join(name);
        if !verify(&path, f.size, &f.sha256) {
            let part = folder.join(format!("{name}.part"));
            if let Ok(m) = part.symlink_metadata() {
                if !m.is_file() {
                    return Err("Invalid cache entry".into());
                }
                if m.len() >= f.size {
                    fs::remove_file(&part).map_err(|e| e.to_string())?
                }
            }
            let mut child = Command::new("/usr/bin/curl")
                .args([
                    "-q",
                    "--fail",
                    "--silent",
                    "--location",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                    "--max-redirs",
                    "6",
                    "--retry",
                    "2",
                    "--speed-time",
                    "45",
                    "--speed-limit",
                    "1024",
                    "--continue-at",
                    "-",
                    "--output",
                ])
                .arg(&part)
                .arg(&f.url)
                .stdin(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?;
            let mut last_percent = None;
            loop {
                if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                    if !status.success() {
                        if status.code() == Some(33) {
                            let _ = fs::remove_file(&part);
                        }
                        return Err(format!("Download interrupted ({status}). Retry to resume."));
                    }
                    break;
                }
                let n = part.metadata().map(|m| m.len()).unwrap_or(0);
                if n > f.size {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Unexpected model size".into());
                }
                let percent = (completed + n) * 100 / total;
                if last_percent != Some(percent) {
                    notify(completed + n, total, true);
                    last_percent = Some(percent);
                }
                std::thread::sleep(Duration::from_millis(330));
            }
            if !verify(&part, f.size, &f.sha256) {
                let _ = fs::remove_file(&part);
                return Err("Model checksum mismatch".into());
            }
            fs::File::open(&part)
                .and_then(|file| file.sync_all())
                .and_then(|_| fs::rename(&part, &path))
                .map_err(|e| e.to_string())?;
        }
        completed += f.size;
        notify(completed, total, false);
    }
    Ok(folder)
}

//! Materialize text-only proposals under Application Support. The project is never a write target.
use crate::Result;
use std::{
    fs,
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
fn safe(s: &str) -> Result<&Path> {
    let p = Path::new(s);
    if s.is_empty()
        || s.contains(['\\', '\0', ':'])
        || s.len() > 320
        || p.components()
            .any(|c| !matches!(c,Component::Normal(x) if !x.to_string_lossy().starts_with('.')))
        || !matches!(
            p.extension().and_then(|s| s.to_str()),
            Some(
                "js" | "jsx"
                    | "ts"
                    | "tsx"
                    | "css"
                    | "html"
                    | "md"
                    | "rs"
                    | "py"
                    | "swift"
                    | "vue"
                    | "scss"
                    | "json"
                    | "svelte"
                    | "txt"
            )
        )
    {
        return Err("Unsupported proposal path".into());
    }
    Ok(p)
}
fn range(s: &str, sign: char) -> Result<(usize, usize)> {
    let field = s.strip_prefix(sign).ok_or("Bad range")?;
    let (v, n) = field.split_once(',').unwrap_or((field, "1"));
    let v: usize = v.parse().map_err(|_| "Invalid line")?;
    let n = n.parse().map_err(|_| "Invalid count")?;
    Ok((
        if n == 0 {
            v
        } else {
            v.checked_sub(1).ok_or("Invalid offset")?
        },
        n,
    ))
}
pub fn materialize(project: &Path, diff: &str) -> Result<Vec<(PathBuf, String)>> {
    if diff.len() > 100_000 || diff.contains('\0') {
        return Err("Patch size or encoding".into());
    }
    let root = project.canonicalize().map_err(|e| e.to_string())?;
    let mut lines = diff.lines().peekable();
    let mut out = Vec::new();
    while let Some(line) = lines.next() {
        if line.starts_with("diff --git ")
            || line.starts_with("index ")
            || line.starts_with("new file mode ")
            || line.is_empty()
        {
            continue;
        }
        let old = line.strip_prefix("--- ").ok_or("Expected unified diff")?;
        let dest = safe(
            lines
                .next()
                .and_then(|l| l.strip_prefix("+++ b/"))
                .ok_or("Missing destination")?,
        )?;
        if out.len() >= 16 || out.iter().any(|(name, _): &(PathBuf, String)| name == dest) {
            return Err("Duplicate or excessive file edits".into());
        }
        let path = root.join(dest);
        let original = if old == "/dev/null" {
            if path.exists() {
                return Err("Destination exists".into());
            }
            String::new()
        } else {
            if safe(old.strip_prefix("a/").ok_or("Missing source")?)? != dest
                || path.canonicalize().ok().as_ref() != Some(&path)
                || !path.is_file()
                || path.metadata().map_err(|e| e.to_string())?.len() > 1_000_000
            {
                return Err("Source missing, linked, renamed or too large".into());
            }
            fs::read_to_string(path).map_err(|e| e.to_string())?
        };
        let src: Vec<_> = original.lines().collect();
        let mut dst = Vec::new();
        let mut pos = 0;
        let mut hunks = 0;
        while lines.peek().is_some_and(|l| l.starts_with("@@ ")) {
            let mut h = lines.next().unwrap().split_whitespace().skip(1);
            let (from, remove) = range(h.next().ok_or("Missing source range")?, '-')?;
            let (to, add) = range(h.next().ok_or("Missing destination range")?, '+')?;
            if h.next() != Some("@@") || from < pos || from > src.len() {
                return Err("Invalid hunk".into());
            }
            dst.extend_from_slice(&src[pos..from]);
            pos = from;
            if dst.len() != to {
                return Err("Offset mismatch".into());
            }
            while pos - from < remove || dst.len() - to < add {
                let line = lines.next().ok_or("Short hunk")?;
                let body = line.get(1..).ok_or("Invalid prefix")?;
                match line.as_bytes()[0] {
                    b' ' | b'-' => {
                        if src.get(pos) != Some(&body) {
                            return Err("Source changed".into());
                        }
                        pos += 1;
                        if line.starts_with(' ') {
                            dst.push(body)
                        }
                    }
                    b'+' => dst.push(body),
                    _ => return Err("Unknown diff line".into()),
                }
            }
            if pos - from != remove || dst.len() - to != add {
                return Err("Incorrect counts".into());
            }
            hunks += 1
        }
        if hunks == 0 {
            return Err("Empty change".into());
        }
        dst.extend_from_slice(&src[pos..]);
        out.push((
            dest.to_owned(),
            if dst.is_empty() {
                String::new()
            } else {
                dst.join("\n") + "\n"
            },
        ))
    }
    if out.is_empty() {
        return Err("Missing changes".into());
    }
    Ok(out)
}
pub fn save(root: &Path, project: &Path, id: u64, answer: &str) -> Result<String> {
    let store = root.join("Proposals");
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let dir = store.join(format!("{stamp}-{id}"));
    let io = |e: std::io::Error| e.to_string();
    fs::create_dir_all(&store).map_err(io)?;
    fs::create_dir(&dir).map_err(io)?;
    fs::write(dir.join("review.txt"), answer).map_err(io)?;
    let Some(diff) = answer
        .split_once("```diff\n")
        .and_then(|(_, v)| v.split_once("\n```"))
        .map(|x| x.0)
    else {
        return Ok("Review saved. No patch provided.".into());
    };
    fs::write(dir.join("changes.patch"), diff).map_err(io)?;
    let files = match materialize(project, diff) {
        Ok(v) => v,
        Err(e) => return Ok(format!("Patch saved for review only. {e}")),
    };
    let count = files.len();
    for (file, body) in files {
        let path = dir.join("pending").join(file);
        fs::create_dir_all(path.parent().unwrap()).map_err(io)?;
        fs::write(path, body).map_err(io)?
    }
    fs::rename(dir.join("pending"), dir.join("preview")).map_err(io)?;
    Ok(format!(
        "{count} proposed files prepared. Original unchanged."
    ))
}

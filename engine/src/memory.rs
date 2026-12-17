//! What Flash knows about the person, and what it did with them. Two plain text files they can
//! open and edit: `memory.txt` holds one fact per line, `journal.txt` one line per request.
use super::*;
use std::{fs, io::{Read, Seek, SeekFrom, Write as _}, process::Command};

/// Facts and journal lines given to every new request.
const FACTS: usize = 80;
const RECENT: usize = 16;

/// The local time as the prompt and journal show it, formatted in process: no `date` to spawn.
fn local_time() -> String {
    #[repr(C)]
    struct Tm([i32; 9], std::ffi::c_long, *const std::ffi::c_char);
    extern "C" {
        fn time(at: *mut i64) -> i64;
        fn localtime_r(at: *const i64, out: *mut Tm) -> *mut Tm;
        fn strftime(out: *mut u8, most: usize, format: *const std::ffi::c_char, tm: *const Tm) -> usize;
    }
    let mut tm = Tm([0; 9], 0, std::ptr::null());
    let mut out = [0u8; 64];
    let n = unsafe {
        let now = time(std::ptr::null_mut());
        if localtime_r(&now, &mut tm).is_null() { return String::new(); }
        strftime(out.as_mut_ptr(), out.len(), c"%a %d %b %H:%M".as_ptr(), &tm)
    };
    String::from_utf8_lossy(&out[..n]).into_owned()
}

// Skip the first fragment before decoding UTF-8. Hand-edited lines can exceed the window.
fn journal_tail(path: &std::path::Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(8192);
    if start > 0 {
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::with_capacity(8192);
        file.read_to_end(&mut bytes)?;
        if let Some(i) = bytes.iter().position(|&b| b == b'\n') {
            if let Ok(tail) = std::str::from_utf8(&bytes[i + 1..]) {
                if tail.lines().rev().nth(RECENT - 1).is_some() {
                    return Ok(tail.to_owned());
                }
            }
        }
        file.rewind()?;
    }
    let mut all = String::new();
    file.read_to_string(&mut all)?;
    Ok(all)
}

fn flat(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    text.chars().take(most).collect()
}
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2)
        .map(str::to_owned)
        .collect()
}

impl Runtime {
    /// The two files, to open for the person.
    pub fn memory_files(&self) -> [PathBuf; 2] {
        let _ = self.facts();
        if !self.journal_file().exists() {
            let _ = fs::write(self.journal_file(), "");
        }
        [self.facts_file(), self.journal_file()]
    }
    fn facts_file(&self) -> PathBuf {
        self.root.join("memory.txt")
    }
    fn journal_file(&self) -> PathBuf {
        self.root.join("journal.txt")
    }
    fn facts(&self) -> Vec<String> {
        let path = self.facts_file();
        if !path.exists() {
            // Their name, from the Mac's own account, is the first thing Flash knows.
            let name = Command::new("/usr/bin/id").arg("-F").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
            let first = name.filter(|n| !n.is_empty()).map(|n| format!("Their name is {n}.\n")).unwrap_or_default();
            let _ = fs::write(&path, first);
        }
        fs::read_to_string(path).unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect()
    }
    /// Everything a new request should know: who they are and what happened lately.
    pub(super) fn memory(&self) -> String {
        let facts = self.facts();
        let journal = journal_tail(&self.journal_file()).unwrap_or_default();
        let recent: Vec<&str> = journal.lines().rev().take(RECENT).collect();
        let mut out = format!("Now: {}", local_time());
        if !facts.is_empty() {
            out += "\nWhat you know about them:\n";
            out += &facts.iter().rev().take(FACTS).rev().map(|f| format!("- {f}")).collect::<Vec<_>>().join("\n");
        }
        if !recent.is_empty() {
            out += "\nWhat you did together lately, newest last:\n";
            out += &recent.into_iter().rev().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n");
        }
        out
    }
    pub fn recent_history(&self) -> Result<Vec<String>> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?.as_secs();
        let journal = match fs::read_to_string(self.journal_file()) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.to_string()),
        };
        Ok(journal.lines().rev().filter_map(|line| {
            let (epoch, entry) = line.split_once(' ')?;
            let age = now.checked_sub(epoch.parse::<u64>().ok()?)?;
            (age < 86400).then(|| entry.to_owned())
        }).collect())
    }
    /// One line in the journal for a request and what came of it.
    pub(super) fn note(&self, asked: &str, outcome: &str) {
        let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let line = format!("{epoch} {} | {} | {}\n", local_time(), flat(asked, 160), flat(outcome, 200));
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(self.journal_file()) {
            let _ = file.write_all(line.as_bytes());
        }
    }
    pub(super) fn keep(&self, fact: &str) -> Result<String> {
        let fact = flat(fact, 240);
        if fact.is_empty() {
            return Err("nothing to remember".into());
        }
        let mut facts = self.facts();
        facts.retain(|f| !f.eq_ignore_ascii_case(&fact));
        facts.push(fact);
        fs::write(self.facts_file(), facts.join("\n") + "\n").map_err(|e| e.to_string())?;
        Ok("remembered".into())
    }
    /// Removes facts that share most of their words with `what`.
    pub(super) fn drop_fact(&self, what: &str) -> Result<String> {
        let wanted = words(what);
        let facts = self.facts();
        let keep: Vec<&String> = facts
            .iter()
            .filter(|f| {
                let have = words(f);
                let same = wanted.iter().filter(|w| have.contains(w)).count();
                wanted.is_empty() || same * 2 < wanted.len().max(1)
            })
            .collect();
        let gone = facts.len() - keep.len();
        fs::write(self.facts_file(), keep.iter().map(|f| f.as_str()).collect::<Vec<_>>().join("\n") + "\n").map_err(|e| e.to_string())?;
        Ok(if gone == 0 { "nothing matched".into() } else { format!("forgot {gone}") })
    }
    /// Facts and journal lines about `what`, from all time.
    pub(super) fn recall(&self, what: &str) -> String {
        let wanted = words(what);
        let journal = fs::read_to_string(self.journal_file()).unwrap_or_default();
        let mut found: Vec<(usize, String)> = self
            .facts()
            .into_iter()
            .chain(journal.lines().map(str::to_owned))
            .filter_map(|line| {
                let have = words(&line);
                let score = wanted.iter().filter(|w| have.contains(w)).count();
                (score > 0).then_some((score, line))
            })
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0));
        if found.is_empty() {
            return "nothing about that in memory".into();
        }
        found.into_iter().take(15).map(|(_, l)| l).collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Quiet;
    impl Host for Quiet {
        fn emit(&self, _: Value) {}
        fn native(&self, _: Value) -> Result<Value> {
            Ok(Value::Null)
        }
        fn pcm(&self, _: &[f32]) -> f64 {
            0.
        }
    }
    #[test]
    fn local_time_matches_date() {
        let ours = local_time();
        let theirs = Command::new("/bin/date").arg("+%a %d %b %H:%M").env("LC_ALL", "C").output().unwrap();
        let theirs = String::from_utf8_lossy(&theirs.stdout).trim().to_owned();
        // The minute can turn between the two reads.
        assert_eq!(ours.len(), theirs.len(), "{ours} vs {theirs}");
        assert_eq!(ours[..10], theirs[..10], "{ours} vs {theirs}");
        let started = std::time::Instant::now();
        for _ in 0..1000 { std::hint::black_box(local_time()); }
        println!("local_time: {:.2} us", started.elapsed().as_secs_f64() * 1000.);
    }

    #[test]
    fn tail_matches_full_journal() {
        let path = std::env::temp_dir().join(format!("flash-tail-{}", std::process::id()));
        for data in [String::new(), "x\r\n".repeat(16), "🦀".repeat(3000) + &"a\n".repeat(17),
                     "旧\n".repeat(3000) + &"🦀".repeat(3000), "abc\n".repeat(5000) + "last"] {
            fs::write(&path, &data).unwrap();
            let tail = journal_tail(&path).unwrap();
            assert!(tail.lines().rev().take(RECENT).eq(data.lines().rev().take(RECENT)));
        }
        fs::remove_file(path).unwrap();
    }

    #[test]
    #[ignore = "headless timing comparison"]
    fn bench_memory() {
        fn median(mut work: impl FnMut()) -> f64 {
            work();
            let mut times = Vec::new();
            for _ in 0..21 {
                let start = std::time::Instant::now();
                work();
                times.push(start.elapsed());
            }
            times.sort();
            times[10].as_secs_f64() * 1e6
        }
        let root = std::env::temp_dir().join(format!("flash-memory-bench-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let app = Runtime::new(Arc::new(Quiet), root.clone());
        fs::write(app.facts_file(), "Likes tea.\n").unwrap();
        for count in [16, 10_000] {
            let data: String = (0..count).map(|i| format!(
                "1700000000 Mon 01 Jan 12:00 | Review the notes for project {i} | {}\n",
                "Meeting summary. ".repeat(8)
            )).collect();
            fs::write(app.journal_file(), data).unwrap();
            let us = median(|| { std::hint::black_box(app.memory()); });
            let prompt = app.memory();
            assert_eq!(prompt.matches("Review the notes").count(), RECENT);
            assert!(prompt.contains(&format!("project {} |", count - 1)));
            println!("{count} rows: {us:.3} us");
        }
        println!("append: {:.3} us", median(|| app.note("Open Calendar", "Opened.")));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remembers_them_and_what_was_done() {
        let root = std::env::temp_dir().join(format!("flash-memory-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let app = Runtime::new(Arc::new(Quiet), root.clone());
        app.keep("Their mom is called Anita and her birthday is May 3").unwrap();
        app.keep("They like lo-fi playlists while coding").unwrap();
        app.note("make me a lo-fi playlist", "Done, twelve songs saved.");
        fs::write(app.journal_file(), "0 old\nlegacy entry\n18446744073709551615 future\n".to_owned() + &fs::read_to_string(app.journal_file()).unwrap()).unwrap();
        let recent = app.recent_history().unwrap();
        assert_eq!(recent.len(), 1);
        assert!(recent[0].contains("lo-fi playlist"));
        let memory = app.memory();
        assert!(memory.contains("Anita") && memory.contains("lo-fi playlists"), "{memory}");
        assert!(memory.contains("make me a lo-fi playlist | Done, twelve songs saved."), "{memory}");
        assert!(app.recall("mom birthday").contains("May 3"));
        assert!(app.recall("playlist").contains("twelve songs"));
        assert_eq!(app.drop_fact("mom's birthday Anita").unwrap(), "forgot 1");
        assert!(!app.memory().contains("Anita"));
        assert!(app.memory().contains("lo-fi"), "Only what matched is forgotten");
        fs::remove_dir_all(&root).unwrap();
    }
}

//! Requests with one obvious meaning run here, in milliseconds, without a planner turn. Each
//! one is verified on the Mac. Failures are terminal to avoid duplicate actions.
use super::*;

/// A whole request Flash can do by itself.
#[derive(Debug, PartialEq)]
pub(super) enum Local {
    Open(String),
    Volume(Volume),
    Key(&'static str),
    Appearance(&'static str),
}
#[derive(Debug, PartialEq)]
pub(super) enum Volume {
    By(i32),
    To(u32),
    Mute(bool),
}

/// Sites people name by brand. Anything else that names an app opens the app.
const SITES: &[(&str, &str)] = &[
    ("youtube", "https://www.youtube.com"),
    ("gmail", "https://mail.google.com"),
    ("google", "https://www.google.com"),
    ("x", "https://x.com/home"),
    ("twitter", "https://x.com/home"),
    ("github", "https://github.com"),
    ("reddit", "https://www.reddit.com"),
    ("linkedin", "https://www.linkedin.com"),
    ("netflix", "https://www.netflix.com"),
    ("google calendar", "https://calendar.google.com"),
    ("google drive", "https://drive.google.com"),
    ("google docs", "https://docs.google.com"),
    ("chatgpt", "https://chatgpt.com"),
    ("claude", "https://claude.ai"),
    ("wikipedia", "https://www.wikipedia.org"),
    ("amazon", "https://www.amazon.com"),
    ("instagram", "https://www.instagram.com"),
    ("facebook", "https://www.facebook.com"),
    ("whatsapp web", "https://web.whatsapp.com"),
    ("spotify web", "https://open.spotify.com"),
];

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('’', "'")
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '.' || c == '-'))
        .map(|w| w.trim_matches('.').to_owned())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Parses the whole utterance. A request with anything more than one plain action is `None`.
pub(super) fn route(text: &str) -> Option<Local> {
    let mut w = words(text);
    // Politeness and address carry no meaning here.
    loop {
        let before = w.len();
        for lead in [&["hey"][..], &["flash"], &["please"], &["can", "you"], &["could", "you"], &["would", "you"],
            &["will", "you"], &["go", "ahead", "and"], &["just"], &["okay"], &["ok"]] {
            if w.len() > lead.len() && w[..lead.len()].iter().map(String::as_str).eq(lead.iter().copied()) {
                w.drain(..lead.len());
            }
        }
        while matches!(w.last().map(String::as_str), Some("please" | "now" | "flash" | "thanks" | "for" | "me")) && w.len() > 1 {
            // "for me" only as a pair at the end.
            if w.last().unwrap() == "me" && w.len() > 2 && w[w.len() - 2] == "for" {
                w.truncate(w.len() - 2);
            } else if w.last().unwrap() != "me" && w.last().unwrap() != "for" {
                w.pop();
            } else {
                break;
            }
        }
        if w.len() == before {
            break;
        }
    }
    let joined = w.join(" ");
    // One action only. Joined or conditional requests are for the planner.
    if w.is_empty() || w.iter().any(|x| matches!(x.as_str(), "and" | "then" | "after" | "if" | "when" | "but" | "also")) {
        return None;
    }
    let s = joined.as_str();
    match s {
        "volume up" | "turn it up" | "turn the volume up" | "turn up the volume" | "louder" | "make it louder" | "raise the volume" => {
            return Some(Local::Volume(Volume::By(12)))
        }
        "volume down" | "turn it down" | "turn the volume down" | "turn down the volume" | "quieter" | "make it quieter"
        | "lower the volume" | "turn it down a bit" => return Some(Local::Volume(Volume::By(-12))),
        "mute" | "mute the sound" | "mute sound" | "mute the volume" | "mute volume" | "mute audio" | "mute the audio"
        | "mute the mac" => return Some(Local::Volume(Volume::Mute(true))),
        "unmute" | "unmute the sound" | "unmute sound" | "unmute the volume" | "unmute audio" | "unmute the mac" => {
            return Some(Local::Volume(Volume::Mute(false)))
        }
        "play" | "pause" | "resume" | "play music" | "pause music" | "pause the music" | "resume the music"
        | "pause the video" | "play the video" | "resume the video" => return Some(Local::Key("playpause")),
        "next" | "next song" | "next track" | "skip" | "skip this song" | "skip song" | "skip track" | "skip this track"
        | "play the next song" => return Some(Local::Key("next")),
        "previous" | "previous song" | "previous track" | "last song" | "go back a song" | "play the previous song" => {
            return Some(Local::Key("previous"))
        }
        "brightness up" | "brighter" | "make the screen brighter" | "turn up the brightness" => return Some(Local::Key("brightnessup")),
        "brightness down" | "dimmer" | "make the screen dimmer" | "turn down the brightness" => {
            return Some(Local::Key("brightnessdown"))
        }
        "dark mode" | "turn on dark mode" | "switch to dark mode" | "go dark" | "dark mode on" | "turn off light mode" => {
            return Some(Local::Appearance("dark"))
        }
        "light mode" | "turn on light mode" | "switch to light mode" | "light mode on" | "turn off dark mode" => {
            return Some(Local::Appearance("light"))
        }
        _ => {}
    }
    // "set the volume to 40" / "volume 40 percent"
    let number = w.iter().find_map(|x| x.trim_end_matches('%').parse::<u32>().ok()).filter(|n| *n <= 100);
    if let Some(n) = number {
        if s.starts_with("set the volume to") || s.starts_with("set volume to") || s.starts_with("volume to") || s.starts_with("volume at")
            || (s.starts_with("volume ") && w.len() <= 3)
        {
            return Some(Local::Volume(Volume::To(n)));
        }
    }
    for verb in ["open up", "open", "launch", "start", "bring up", "switch to", "go to"] {
        let Some(rest) = s.strip_prefix(verb).and_then(|r| r.strip_prefix(' ')) else { continue };
        let rest = rest.strip_prefix("the ").unwrap_or(rest);
        let rest = rest.strip_suffix(" app").unwrap_or(rest);
        // An app or site is a name of a few words, never a description of a goal.
        const DESCRIBES: [&str; 22] = ["my", "a", "an", "new", "latest", "last", "first", "from", "to", "with", "about", "in", "on",
            "of", "for", "that", "this", "it", "email", "message", "file", "tab"];
        if rest.is_empty() || rest.split(' ').count() > 4 || rest.split(' ').any(|w| DESCRIBES.contains(&w)) {
            return None;
        }
        if let Some((_, url)) = SITES.iter().find(|(name, _)| *name == rest) {
            return Some(Local::Open((*url).into()));
        }
        // A bare domain, or an app name. The Mac checks the app is installed.
        if rest.contains('.') && !rest.contains(' ') {
            return Some(Local::Open(format!("https://{rest}")));
        }
        if verb == "go to" || verb == "start" {
            return None;
        }
        return Some(Local::Open(rest.into()));
    }
    None
}

fn osascript(script: &str) -> Result<String> {
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", script])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

pub(super) struct Action {
    plan: Local,
    words: String,
    stops: u64,
}

/// Serialize foreground actions in arrival order. Stale work cannot survive a global stop.
pub(super) fn work(weak: std::sync::Weak<Runtime>, pending: Receiver<Action>) {
    for Action { plan, words, stops } in pending {
        let Some(app) = weak.upgrade() else { break };
        let id = app.id();
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut jobs = app.jobs.lock().unwrap();
            if app.stops.load(Ordering::Acquire) != stops { continue; }
            jobs.insert(id, stop.clone());
        }
        let began = Instant::now();
        app.emit(id, "begin", json!({"goal": words, "local": true}));
        let result = if stop.load(Ordering::Acquire) {
            Err("Stopped".into())
        } else {
            app.run_local(id, &plan)
        };
        app.jobs.lock().unwrap().remove(&id);
        if stop.load(Ordering::Acquire) || app.stops.load(Ordering::Acquire) != stops {
            app.emit(id, "end", "Stopped");
            continue;
        }
        let ms = began.elapsed().as_millis() as u64;
        app.emit(id, "timing", json!({"local_ms": ms}));
        match result {
            Ok(note) => {
                app.emit(id, "end", "Done");
                app.brain.remember(format!("They said: {words}"));
                app.brain.remember(format!("You did it: {note}"));
                app.note(&words, &note);
            }
            Err(why) => {
                app.emit(id, "error", &why);
                app.speak(id, &why);
            }
        }
    }
}

impl Runtime {
    /// True when Flash took the request itself. Report a failed check on the same card.
    pub(super) fn local(self: &Arc<Self>, text: &str, stops: u64) -> Result<bool> {
        // Beside running tasks, words may be about them: the planner decides.
        if !self.live.lock().unwrap().is_empty() {
            return Ok(false);
        }
        let Some(plan) = route(text) else { return Ok(false) };
        self.actions.send(Action { plan, words: text.into(), stops })
            .map_err(|_| "Local action worker stopped")?;
        Ok(true)
    }

    fn run_local(&self, id: u64, plan: &Local) -> Result<String> {
        match plan {
            Local::Open(target) => {
                self.grab(id)?;
                let done = self.host.native(json!({"cmd":"act","verb":"open","at":[],"text":target,"fresh":false}));
                self.free(id);
                // Native open returns only once the app or page is in front with a window.
                let done = done?;
                let note = done["note"].as_str().unwrap_or_default();
                if note.is_empty() {
                    return Err("no visible result".into());
                }
                Ok(note.into())
            }
            Local::Key(key) => {
                self.grab(id)?;
                let done = self.host.native(json!({"cmd":"act","verb":"key","at":[],"text":key}));
                self.free(id);
                Ok(format!("{key}: {}", done?["note"].as_str().ok_or("No key dispatch receipt")?))
            }
            Local::Appearance(mode) => {
                self.host.native(json!({"cmd":"act","verb":"appearance","at":[],"text":mode}))?;
                let dark = osascript("tell application \"System Events\" to tell appearance preferences to get dark mode")?;
                if (dark == "true") != (*mode == "dark") {
                    return Err("appearance did not change".into());
                }
                Ok(format!("{mode} mode is on"))
            }
            Local::Volume(change) => {
                let script = match change {
                    Volume::By(n) => format!("set volume output volume ((output volume of (get volume settings)) + {n}) without output muted"),
                    Volume::To(n) => format!("set volume output volume {n} without output muted"),
                    Volume::Mute(on) => format!("set volume output muted {on}"),
                };
                let before = osascript("output volume of (get volume settings)")?.parse::<i64>().map_err(|_| "no initial volume reading")?;
                osascript(&script)?;
                let after = osascript("(output volume of (get volume settings) as text) & \",\" & (output muted of (get volume settings) as text)")?;
                let (level, muted) = after.split_once(',').ok_or("no volume reading")?;
                let level = level.parse::<i64>().map_err(|_| "no volume reading")?;
                let ok = match change {
                    Volume::By(n) => (*n > 0 && (level > before || level == 100)) || (*n < 0 && (level < before || level == 0)),
                    Volume::To(n) => (level - *n as i64).abs() <= 2,
                    Volume::Mute(on) => (muted == "true") == *on,
                };
                if !ok {
                    return Err("volume did not change".into());
                }
                Ok(match change {
                    Volume::Mute(true) => "sound muted".into(),
                    _ => format!("volume {level}%"),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn stop_discards_queued_actions_but_allows_the_next_request() {
        struct Desk(Sender<String>, Mutex<Receiver<()>>);
        impl Host for Desk {
            fn emit(&self, _: Value) {}
            fn native(&self, cmd: Value) -> Result<Value> {
                if cmd["verb"] == "open" {
                    let target = cmd["text"].as_str().unwrap();
                    self.0.send(target.to_owned()).unwrap();
                    if target == "safari" {
                        self.1.lock().unwrap().recv_timeout(Duration::from_secs(2)).unwrap();
                    }
                }
                Ok(json!({"note":"In front"}))
            }
            fn pcm(&self, _: &[f32]) -> f64 { unreachable!() }
        }
        let (tx, seen) = mpsc::channel();
        let (release, rx) = mpsc::channel();
        let dir = std::env::temp_dir().join(format!("flash-queue-{}", std::process::id()));
        let app = Runtime::new(Arc::new(Desk(tx, Mutex::new(rx))), dir);
        let next = || seen.recv_timeout(Duration::from_secs(2)).unwrap();
        app.hear("open Safari").unwrap();
        assert_eq!(next(), "safari");
        app.hear("open Calculator").unwrap();
        app.stop(None);
        app.hear("open Notes").unwrap();
        release.send(()).unwrap();
        assert_eq!(next(), "notes");
    }

    use super::*;
    #[test]
    fn plain_requests_route_locally() {
        assert_eq!(route("Open Safari."), Some(Local::Open("safari".into())));
        assert_eq!(route("hey flash, open up google chrome please"), Some(Local::Open("google chrome".into())));
        assert_eq!(route("open YouTube"), Some(Local::Open("https://www.youtube.com".into())));
        assert_eq!(route("go to github.com"), Some(Local::Open("https://github.com".into())));
        assert_eq!(route("Turn it down a bit."), Some(Local::Volume(Volume::By(-12))));
        assert_eq!(route("set the volume to 40 percent"), Some(Local::Volume(Volume::To(40))));
        assert_eq!(route("Next song."), Some(Local::Key("next")));
        assert_eq!(route("pause"), Some(Local::Key("playpause")));
        assert_eq!(route("switch to dark mode"), Some(Local::Appearance("dark")));
        assert_eq!(route("mute"), Some(Local::Volume(Volume::Mute(true))));
    }
    #[test]
    fn anything_more_goes_to_the_planner() {
        for said in [
            "open chrome and search for jazz",
            "open my email",
            "open a new tab",
            "open the latest email from sam",
            "I want you to start find me the best design feed on X",
            "open notes and write down buy milk tomorrow",
            "what is the capital of france",
            "scroll down",
            "play some jazz",
            "go to the settings page",
            "start a timer",
            "pause the video then mute",
            "",
        ] {
            assert_eq!(route(said), None, "{said}");
        }
    }
}

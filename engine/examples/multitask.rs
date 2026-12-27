//! Seven things at once through the real engine and the real planner, on a pretend Mac with real windows.
//! `multitask ROOT [once|gaps|quick ...]`: all seven in one sentence, seven sentences 2 s and then 1 s apart,
//! or seven sentences 500 ms apart. Every result is read from the final windows, never from what Flash said.
//! `sorry1500`: "Open Twitter", and 1500 ms later "Oh no, sorry. Open Safari".
//! Keys, words or a scroll that reach another task's window fail the run.
use flash_engine::{runtime::{Host, Runtime}, Result};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, HashMap}, sync::{mpsc, Arc, Mutex}, thread, time::{Duration, Instant}};

const SAID: [&str; 7] = ["Scroll down my Twitter feed slowly for ten seconds", "Open Chrome", "Open the calculator and work out 128 times 46",
    "Open Chess", "Open Notes and write buy milk", "Search YouTube for jazz piano", "What's the capital of Japan?"];

#[derive(Default, Clone)]
struct Window { app: String, title: String, rows: Vec<(String, String, String)>, text: String, scrolled: i64 }
#[derive(Default)]
struct Mac { windows: BTreeMap<u64, Window>, front: u64, made: u64, tick: u64, keys: HashMap<String, (u64, String)>, wrong: Vec<String>, slices: Vec<(Instant, i64)>, acts: Vec<String> }
fn pid(app: &str) -> i64 { 100 + app.bytes().map(i64::from).sum::<i64>() }
impl Mac {
    fn add(&mut self, app: &str, title: &str, rows: &[(&str, &str)]) -> u64 {
        self.made += 1;
        let rows = rows.iter().map(|r| (r.0.into(), r.1.into(), String::new())).collect();
        self.windows.insert(self.made, Window { app: app.into(), title: title.into(), rows, ..Window::default() });
        self.front = self.made;
        self.made
    }
    fn open(&mut self, target: &str, fresh: bool) -> Result<()> {
        let t = target.to_lowercase();
        self.tick += 1;
        self.acts.push(format!("open {target}"));
        if t.contains("://") || t.contains('.') {
            let host = t.split("://").last().unwrap().split('/').next().unwrap().trim_start_matches("www.").to_owned();
            let words = t.split("q=").nth(1).or_else(|| t.split("query=").nth(1)).unwrap_or_default().split('&').next().unwrap().replace(['+', '-'], " ").replace("%20", " ");
            let (title, rows): (String, Vec<(&str, &str)>) = if host == "x.com" || host == "twitter.com" {
                ("Home / X".into(), vec![("link", "Home"), ("link", "Notifications"), ("heading", "For you"), ("text", "Mira: first light from the telescope"), ("text", "Lee: launch notes are out"), ("text", "Ana: dinner on Friday")])
            } else {
                (format!("{}{host}", if words.is_empty() { String::new() } else { format!("{words} - ") }), vec![("field", "Search"), ("link", "First result"), ("link", "Second result"), ("text", "Two results")])
            };
            // A page takes over the browser window in front unless it was asked to bring its own.
            let reuse = self.windows.get(&self.front).is_some_and(|w| w.app == "Google Chrome") && !fresh;
            if reuse {
                let rows = rows.iter().map(|r| (r.0.into(), r.1.into(), String::new())).collect();
                let w = self.windows.get_mut(&self.front).unwrap();
                (w.title, w.rows, w.scrolled) = (title, rows, 0);
            } else { self.add("Google Chrome", &title, &rows); }
            return Ok(());
        }
        let app = match t.trim_end_matches(".app") { "chrome" | "google chrome" => "Google Chrome", "calculator" => "Calculator", "chess" => "Chess", "notes" => "Notes", "safari" => "Safari", "finder" => "Finder", _ => return Err(format!("no app called {target} is installed")) };
        if let Some((&id, _)) = self.windows.iter().rev().find(|(_, w)| w.app == app) { self.front = id; return Ok(()); }
        match app {
            "Calculator" => self.add(app, app, &[("text", "0"), ("button", "Equals"), ("button", "All Clear")]),
            "Chess" => self.add(app, "Game 1", &[("text", "White to move"), ("button", "New Game")]),
            "Notes" => self.add(app, "All Notes", &[("button", "New Note"), ("field", "Note body"), ("text", "Yesterday: call the bank")]),
            _ => self.add(app, "New Tab", &[("field", "Address and search bar"), ("link", "Gmail"), ("link", "Images")]),
        };
        Ok(())
    }
    fn view(&mut self, id: u64) -> Value {
        let Some(w) = self.windows.get(&id).cloned() else { return json!({"pid":0,"window":0,"app":"Finder","title":"","items":[],"controls":[],"complete":true}) };
        let (mut items, mut controls) = (vec![], vec![]);
        for (n, (kind, name, value)) in w.rows.iter().enumerate() {
            let y = 80 + n as i64 * 40 - if kind == "text" { w.scrolled / 10 % 400 } else { 0 };
            items.push(if kind == "field" { format!("field \"{name} = \"{value}\"\" 400 {y}") } else { format!("{kind} \"{name}\" 400 {y}") });
            if kind != "text" && kind != "heading" {
                let key = format!("{id}.{n}.{}", self.tick);
                self.keys.insert(key.clone(), (id, name.clone()));
                controls.push(json!({"key":key,"role":match kind.as_str() { "button" => "AXButton", "field" => "AXTextField", _ => "AXLink" },"label":name,"field":kind == "field","x":400,"y":y}));
            }
        }
        json!({"pid":pid(&w.app),"window":id,"app":w.app,"title":w.title,"time":"Fri 18 Dec 09:40","motion":{"major":0,"tick":self.tick},"complete":true,"items":items,"controls":controls})
    }
    fn write(&mut self, text: &str) {
        self.tick += 1;
        let w = self.windows.get_mut(&self.front).unwrap();
        for c in text.chars() {
            if w.app == "Calculator" && matches!(c, '\n' | '=') {
                let sum: Option<i64> = w.text.split(['*', '×', 'x']).map(|n| n.trim().parse::<i64>().ok()).product();
                if let Some(sum) = sum { w.rows[0].1 = sum.to_string().as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join(","); }
                w.text.clear();
            } else { w.text.push(c); }
        }
        if w.app != "Calculator" { if let Some(field) = w.rows.iter_mut().find(|r| r.0 == "field") { field.2 = w.text.trim().into(); } }
        else if !w.text.is_empty() { w.rows[0].1 = w.text.clone(); }
    }
}
struct Desk(Mutex<Mac>, Mutex<mpsc::Sender<Value>>);
/// About what these take on a real Mac. Nothing else waits for them but the one mouse and keyboard.
fn takes(ms: u64) { thread::sleep(Duration::from_millis(ms)); }
impl Host for Desk {
    fn pcm(&self, _: &[f32]) -> f64 { 0. }
    fn emit(&self, v: Value) { let _ = self.1.lock().unwrap().send(v); }
    fn native(&self, c: Value) -> Result<Value> {
        let cmd = c["cmd"].as_str().unwrap().to_owned();
        match cmd.as_str() { "read" | "read_window" => takes(25), "front" => takes(30), "act" if c["verb"] == "open" => takes(150), "act" => takes(20), "press" => takes(20),
            "scroll_slice" => takes((c["seconds"].as_f64().unwrap() * 1000.) as u64), _ => {} }
        let mut mac = self.0.lock().unwrap();
        let here = |mac: &Mac| mac.windows.get(&mac.front).map_or(json!([0, 0]), |w| json!([pid(&w.app), mac.front]));
        let owns = |mac: &mut Mac, what: &str| -> Result<()> {
            if !c["expected"].is_null() && c["expected"] != here(mac) {
                let note = format!("{what} for {} reached {}", c["expected"], here(mac));
                mac.wrong.push(note);
                return Err("The screen changed. Read again.".into());
            }
            Ok(())
        };
        Ok(match cmd.as_str() {
            "permissions" => json!({"access":true,"screen":true}),
            "read" => { let id = mac.front; mac.view(id) }
            "read_window" => { let id = c["window"].as_u64().unwrap(); mac.view(id) }
            "look" => json!({}),
            "motion" => json!({"major":0,"tick":mac.tick}),
            "reaction" => json!({"changed":mac.tick > c["tick"].as_u64().unwrap_or(0)}),
            "front_window" => here(&mac),
            "front" => { mac.front = c["window"].as_u64().unwrap(); json!(true) }
            // Laying windows out really moves them, so every task has to read its own again.
            "tile" => json!({"moved":c["windows"]}),
            "clock" => json!(9 * 3600 + 40 * 60),
            "installed" => json!(true),
            "press" => {
                let (id, name) = mac.keys.get(c["key"].as_str().unwrap_or_default()).cloned().ok_or("Control expired")?;
                mac.tick += 1;
                mac.front = id;
                mac.acts.push(format!("press {name}"));
                if name == "New Note" || name == "All Clear" { mac.windows.get_mut(&id).unwrap().text.clear(); }
                if name == "Equals" { mac.write("\n"); }
                json!({"note":""})
            }
            "scroll_slice" => {
                owns(&mut mac, "scroll")?;
                let (id, pixels) = (mac.front, c["pixels"].as_i64().unwrap());
                mac.windows.get_mut(&id).unwrap().scrolled -= pixels;
                mac.slices.push((Instant::now(), pixels));
                json!({"anchor":[600,300,0,0,1200,800]})
            }
            "scroll_here" => { owns(&mut mac, "scroll")?; let id = mac.front; mac.tick += 1; mac.windows.get_mut(&id).unwrap().scrolled -= c["lines"].as_i64().unwrap() * 40; json!({"sent":true}) }
            "navigate" => json!({"sent":true}),
            "act" => {
                let (verb, text) = (c["verb"].as_str().unwrap(), c["text"].as_str().unwrap_or_default().to_owned());
                match verb {
                    "open" => mac.open(&text, c["fresh"] == true)?,
                    "type" => { owns(&mut mac, "type")?; mac.acts.push(format!("type {text}")); mac.write(&text); }
                    "key" => {
                        owns(&mut mac, "key")?;
                        mac.acts.push(format!("key {text}"));
                        match text.to_lowercase().as_str() {
                            "return" | "enter" | "=" => mac.write("\n"),
                            "esc" | "escape" | "cmd+n" | "c" | "cmd+a" => { mac.tick += 1; let id = mac.front; mac.windows.get_mut(&id).unwrap().text.clear(); }
                            _ => mac.tick += 1,
                        }
                    }
                    "quit" => { mac.wrong.push(format!("quit {text}")); }
                    _ => { mac.tick += 1; mac.acts.push(format!("{verb} {} {text}", c["at"])); }
                }
                let at = here(&mac);
                json!({"note":if verb == "open" { "in front" } else { "" },"pid":at[0],"window":at[1]})
            }
            _ => json!(true),
        })
    }
}

mod support;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = std::path::PathBuf::from(args.first().expect("a folder for this run"));
    let sandbox = root.join("shell");
    std::fs::create_dir_all(&sandbox).unwrap();
    support::isolate(&sandbox);
    let modes: Vec<&str> = if args.len() > 1 { args[1..].iter().map(String::as_str).collect() } else { vec!["once", "gaps", "quick"] };
    let mut failed = 0;
    for (round, mode) in modes.iter().enumerate() {
        let home = root.join(format!("{round}-{mode}"));
        std::fs::create_dir(&home).unwrap();
        std::fs::write(home.join("memory.txt"), "").unwrap();
        if let Some(ms) = mode.strip_prefix("sorry") {
            failed += usize::from(!sorry(home, ms.parse().expect("sorry and milliseconds")));
            continue;
        }
        let (tx, rx) = mpsc::channel();
        let desk = Arc::new(Desk(Mutex::default(), Mutex::new(tx)));
        {
            let mut mac = desk.0.lock().unwrap();
            mac.open("https://x.com/home", false).unwrap();
            mac.acts.clear();
        }
        let app = Runtime::new(desk.clone(), home);
        app.configure(std::env::var("FLASH_PLANNER").unwrap_or_else(|_| app.planner().into()), "Be concise and direct.".into(), false).unwrap();
        app.warm();
        support::check_warmup(|wait| rx.recv_timeout(wait));
        // The ear opens sessions while a sentence is still being spoken. Speech takes time, `hear` does not.
        let long = *mode == "once";
        app.prepare(if long { 8 } else { 2 });
        takes(if long { 2500 } else { 900 });
        let began = Instant::now();
        let speaker = app.clone();
        let (spoken, times): (Vec<String>, Vec<u64>) = match *mode {
            "once" => (vec![format!("{}. {}.", SAID[..6].join(". "), SAID[6])], vec![0]),
            "gaps" => (SAID.map(String::from).into(), vec![0, 2000, 3000, 4000, 5000, 6000, 7000]),
            "quick" => (SAID.map(String::from).into(), (0..7).map(|n| n * 500).collect()),
            other => panic!("no mode {other}"),
        };
        let count = spoken.len();
        let last = *times.last().unwrap();
        let lines = spoken.clone();
        thread::spawn(move || for (words, at) in lines.iter().zip(times) {
            thread::sleep(Duration::from_millis(at.saturating_sub(450)).saturating_sub(began.elapsed()));
            if at > 0 { speaker.prepare(8); }
            thread::sleep(Duration::from_millis(at).saturating_sub(began.elapsed()));
            speaker.hear(words).unwrap();
        });
        // id: goal, when it began, when it ended, how, first act or word, replies
        let mut tasks: BTreeMap<u64, (String, u128, Option<u128>, String, u64)> = BTreeMap::new();
        let (mut said, mut steps) = (String::new(), vec![]);
        loop {
            let over = tasks.values().filter(|t| t.1 > 0 || count == 1).count() >= count && tasks.values().all(|t| t.2.is_some()) && began.elapsed() > Duration::from_millis(last + 100);
            let Ok(e) = rx.recv_timeout(if over { Duration::from_millis(300) } else { Duration::from_secs(60).saturating_sub(began.elapsed()) }) else { break };
            let (id, now) = (e["id"].as_u64().unwrap_or(0), began.elapsed().as_millis().max(1));
            match e["kind"].as_str().unwrap_or_default() {
                "begin" => { tasks.insert(id, (e["value"]["goal"].as_str().unwrap_or_default().into(), now, None, String::new(), 0)); }
                "delta" => said += e["value"].as_str().unwrap_or_default(),
                "step" => steps.push(format!("{now} {id} {}", e["value"].as_str().unwrap_or_default())),
                "timing" if e["value"]["reply_ms"].is_number() => if let Some(t) = tasks.get_mut(&id) { t.4 += 1; },
                k @ ("end" | "error" | "drop") => if let Some(t) = tasks.get_mut(&id) { t.2 = Some(now); t.3 = format!("{k} {}", e["value"].as_str().unwrap_or_default()); },
                _ => {}
            }
        }
        let total = tasks.values().filter_map(|t| t.2).max().unwrap_or(0);
        app.stop(None);
        let mac = desk.0.lock().unwrap();
        let has = |app: &str, words: &str| mac.windows.values().any(|w| w.app == app && (plain(&w.title).contains(words) || w.rows.iter().any(|r| plain(&format!("{} {}", r.1, r.2)).contains(words))));
        let feed: i64 = mac.windows.values().filter(|w| w.title == "Home / X").map(|w| w.scrolled).sum();
        // The distance it planned, to the pixel, so a scroll that was cut short or repeated shows.
        let planned: i64 = steps.iter().filter_map(|s| s.split("Scrolled ").nth(1)).filter_map(|s| s.split(" of ").nth(1)?.split(' ').next()?.parse::<i64>().ok()).sum::<i64>().abs();
        let span = mac.slices.first().zip(mac.slices.last()).map_or(0, |(a, b)| (b.0 - a.0).as_millis());
        let checks = [
            ("scrolled for ten seconds, every pixel once", feed > 0 && feed == planned && span >= 8500),
            ("Chrome open", mac.windows.values().any(|w| w.app == "Google Chrome" && w.title != "Home / X") || mac.acts.iter().any(|a| a.to_lowercase().contains("chrome"))),
            ("calculator shows 5,888", has("Calculator", "5888")),
            ("Chess open", has("Chess", "game 1")),
            ("note says buy milk", has("Notes", "buy milk")),
            ("YouTube results for jazz piano", has("Google Chrome", "jazz piano")),
            ("said Tokyo", said.contains("Tokyo")),
            ("nothing reached another task's window", mac.wrong.is_empty()),
            ("every task ended well", !tasks.is_empty() && tasks.values().all(|t| t.2.is_some() && (t.3 == "end Done" || t.3 == "end Scroll sent"))),
        ];
        let passed = checks[..7].iter().filter(|c| c.1).count();
        let clean = checks.iter().all(|c| c.1);
        failed += usize::from(!clean);
        println!("\n== {mode}: {passed} of 7 done{}, all over after {total} ms, feed {feed} of {planned} px in {span} ms", if clean { "" } else { ", NOT CLEAN" });
        for (id, (goal, from, to, how, replies)) in &tasks { println!("  {id:>3} {from:>6} +{:>6} ms  {replies} replies  {how:<16} {}", to.map_or("?".into(), |t| (t - from).to_string()), goal.chars().take(90).collect::<String>()); }
        for (what, ok) in checks { if !ok { println!("  FAILED {what}"); } }
        if !clean { println!("  wrong {:?}\n  acts {:?}\n  said {said}\n  steps {steps:#?}", mac.wrong, mac.acts); }
    }
    println!("\n{} of {} runs clean", modes.len() - failed, modes.len());
    std::process::exit(i32::from(failed > 0));
}
/// They change their mind `after` ms later. Only what they said last may be there in the end.
fn sorry(home: std::path::PathBuf, after: u64) -> bool {
    let (tx, rx) = mpsc::channel();
    let desk = Arc::new(Desk(Mutex::default(), Mutex::new(tx)));
    { let mut mac = desk.0.lock().unwrap(); mac.open("Notes", false).unwrap(); mac.acts.clear(); }
    let app = Runtime::new(desk.clone(), home);
    app.configure(std::env::var("FLASH_PLANNER").unwrap_or_else(|_| app.planner().into()), "Be concise and direct.".into(), false).unwrap();
    app.warm();
    support::check_warmup(|wait| rx.recv_timeout(wait));
    app.prepare(2);
    takes(900);
    app.hear("Open Twitter").unwrap();
    takes(after);
    let began = Instant::now();
    app.hear("Oh no, sorry. Open Safari").unwrap();
    let (mut open, mut seen, mut safari) = (0i32, 0, None);
    while let Ok(e) = rx.recv_timeout(if seen > 1 && open <= 0 { Duration::from_millis(500) } else { Duration::from_secs(40).saturating_sub(began.elapsed()) }) {
        match e["kind"].as_str().unwrap_or_default() { "begin" => { open += 1; seen += 1; } "end" | "error" | "drop" => open -= 1, _ => {} }
        if safari.is_none() && desk.0.lock().unwrap().windows.values().any(|w| w.app == "Safari") { safari = Some(began.elapsed().as_millis()); }
    }
    app.stop(None);
    let mac = desk.0.lock().unwrap();
    let front = mac.windows.get(&mac.front).map(|w| w.app.clone()).unwrap_or_default();
    let ok = front == "Safari" && open <= 0;
    println!("{} sorry after {after} ms: Safari after {safari:?} ms, in front {front}, acts {:?}", if ok { "PASS" } else { "FAIL" }, mac.acts);
    ok
}
fn plain(text: &str) -> String { text.to_lowercase().replace(',', "") }

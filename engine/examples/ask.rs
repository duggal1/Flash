//! Real model, pretend desktop. Reads one request per line and prints what Flash would do and when.
//! Usage: ask PICTURE.jpg WIDTH HEIGHT [APP] < requests.txt
use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    io::BufRead,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
struct Pretend {
    picture: String,
    size: (u64, u64),
    app: Mutex<String>,
    events: Mutex<mpsc::Sender<(Instant, Value)>>,
}
impl Pretend {
    fn send(&self, v: Value) {
        let _ = self.events.lock().unwrap().send((Instant::now(), v));
    }
}
impl Host for Pretend {
    fn emit(&self, v: Value) {
        self.send(v)
    }
    fn native(&self, c: Value) -> Result<Value> {
        match c["cmd"].as_str().unwrap_or_default() {
            "look" => Ok(json!({"image":self.picture,"width":self.size.0,"height":self.size.1,
                "hash":format!("{:?}", Instant::now()),"app":*self.app.lock().unwrap(),"title":"","time":"Thu 17 Dec 14:32"})),
            "act" => {
                if c["verb"] == "open" {
                    *self.app.lock().unwrap() = c["text"].as_str().unwrap().into();
                }
                let note = if c["verb"] == "open" { "In front" } else { "" };
                self.send(c);
                Ok(json!({"note":note}))
            }
            "scroll_here" => {
                self.send(json!({"verb":"wheel","text":c["lines"]}));
                Ok(json!({"sent":true}))
            }
            "spot" => Ok(json!({})),
            "sketch" => {
                if let Ok(path) = std::env::var("FLASH_SKETCH") {
                    use std::io::Write;
                    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
                    writeln!(f, "{}", c["text"].as_str().unwrap_or_default()).unwrap();
                }
                Ok(json!(true))
            }
            // FLASH_ITEMS names a file with one control per line, as the real reader writes them.
            "read" => {
                let items: Vec<String> = std::env::var("FLASH_ITEMS")
                    .ok()
                    .and_then(|f| std::fs::read_to_string(f).ok())
                    .map(|t| t.lines().map(str::to_owned).collect())
                    .unwrap_or_default();
                Ok(json!({"pid":7,"window":9,"app":*self.app.lock().unwrap(),"title":"","time":"Thu 17 Dec 14:32","items":items}))
            }
            "clock" => Ok(json!(52320)),
            _ => Ok(json!(true)),
        }
    }
    fn pcm(&self, _: &[f32]) -> f64 {
        0.
    }
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let picture = std::process::Command::new("/usr/bin/base64").args(["-i", &args[1]]).output().unwrap();
    let (tx, rx) = mpsc::channel();
    let host = Arc::new(Pretend {
        picture: String::from_utf8(picture.stdout).unwrap().trim().into(),
        size: (args[2].parse().unwrap(), args[3].parse().unwrap()),
        app: Mutex::new(args.get(4).cloned().unwrap_or("Finder".into())),
        events: Mutex::new(tx),
    });
    let root = std::env::temp_dir().join("flash-ask");
    let app = Runtime::new(host, root.clone());
    // Commands that may create things work in a throwaway home.
    for name in ["Desktop", "Downloads", "Documents"] {
        std::fs::create_dir_all(root.join(name)).unwrap();
    }
    std::env::set_var("FLASH_SHELL_HOME", &root);
    app.configure("haiku".into(), "Be concise and direct.".into(), false).unwrap();
    app.warm();
    loop {
        let (_, e) = rx.recv_timeout(Duration::from_secs(60)).expect("No answer");
        if e["kind"] == "brain" {
            println!("warm {}", e["value"]);
            break;
        }
    }
    for line in std::io::stdin().lock().lines().map_while(std::result::Result::ok) {
        let asked = Instant::now();
        app.hear(&line).unwrap();
        println!("\n\"{line}\"");
        loop {
            let Ok((at, e)) = rx.recv_timeout(Duration::from_secs(60)) else { break println!("  timed out") };
            let ms = (at - asked).as_millis();
            match e["kind"].as_str() {
                Some("delta") => println!("  {ms:>5} say {}", e["value"].as_str().unwrap()),
                Some("review") => {
                    println!("  {ms:>5} ASKS {}", e["value"]["preview"]);
                    // Shell commands would be real, so they are always refused here.
                    let yes = !e["value"]["preview"].as_str().unwrap().contains("run this command");
                    app.approve(e["value"]["grant"].as_u64().unwrap(), yes).unwrap();
                }
                Some("end" | "error" | "drop") => break println!("  {ms:>5} {} {}", e["kind"], e["value"]),
                Some("waiting") => {
                    println!("  {ms:>5} waits for the person");
                    app.hear("okay I did it").unwrap();
                }
                Some("notice" | "voice_setting" | "dictating") => println!("  {ms:>5} {} {}", e["kind"], e["value"]),
                Some("status") if matches!(e["value"].as_str(), Some("Checking")) => println!("  {ms:>5} shell"),
                Some("timing") if e["value"]["habit"] == true => println!("        learned reply, no model"),
                Some("timing") => println!("        first {} reply {}", e["value"]["first_ms"], e["value"]["reply_ms"]),
                None => println!("  {ms:>5} {} {} {}", e["verb"], e["at"], e["text"]),
                _ => {}
            }
        }
    }
}

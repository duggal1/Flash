use super::*;
use std::io::{BufRead, BufReader, Write};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};

struct Browser(Mutex<(ChildStdin, BufReader<ChildStdout>)>);
impl Host for Browser {
    fn emit(&self, _: Value) {}
    fn pcm(&self, _: &[f32]) -> f64 {
        unreachable!()
    }
    fn native(&self, c: Value) -> Result<Value> {
        if c["cmd"] == "act" {
            assert_eq!(c["verb"], "click");
            assert_eq!(c["expected"], json!([7, 101]));
            assert_eq!(c["major"], 0);
        }
        let mut pipes = self.0.lock().unwrap();
        writeln!(pipes.0, "{c}").unwrap();
        let mut line = String::new();
        pipes.1.read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).unwrap();
        match answer["failure"].as_str() {
            Some(why) => Err(why.to_owned()),
            None => Ok(answer["ok"].clone()),
        }
    }
}

#[test]
#[ignore = "paced scheduler, isolated headless Chrome, Node and 4,000 real DOM receipts"]
fn browser_grid_receipts() {
    let mut child = Command::new("node")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .env("FLASH_AX_ONLY", "1")
        .arg("tests/web/host.mjs")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut ready = String::new();
    output.read_line(&mut ready).unwrap();
    assert_eq!(ready.trim(), r#"{"ready":true}"#);
    let browser = Arc::new(Browser(Mutex::new((child.stdin.take().unwrap(), output))));
    assert_eq!(browser.native(json!({"cmd":"grid_start"})).unwrap(), 100);
    let app = Runtime::new(browser.clone(), std::env::temp_dir());
    let index = |n: usize| n * 37 % 100;
    let taps = (0..100)
        .map(|n| {
            let cell = index(n);
            (
                (cell % 10 * 40 + 20) as f64,
                (cell / 10 * 40 + 20) as f64,
                String::new(),
            )
        })
        .collect::<Vec<_>>();
    let start = Instant::now();
    for batch in 1..=40 {
        let mut turn = Turn {
            window: Some((7, 101)),
            major: Some(0),
            ..Turn::default()
        };
        app.taps(1, &taps, &mut turn, &|| false).unwrap();
        let received = browser.native(json!({"cmd":"grid_receipts"})).unwrap();
        let log = received.as_array().expect("DOM did not return events");
        assert_eq!(log.len(), batch * 100);
        for (n, actual) in log.iter().enumerate() {
            assert_eq!(actual.as_u64(), Some(index(n) as u64), "receipt {n}");
        }
        if batch % 10 == 0 {
            let seconds = start.elapsed().as_secs_f64();
            println!(
                "{} correct DOM clicks, {seconds:.3}s, {:.1}/min",
                log.len(),
                log.len() as f64 * 60. / seconds
            );
        }
    }
    drop(app);
    drop(browser);
    assert!(child.wait().unwrap().success());
}

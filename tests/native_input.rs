use flash_engine::{
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc, OnceLock,
    },
    time::Duration,
};
static APP: OnceLock<Arc<Runtime>> = OnceLock::new();
static COUNT: AtomicUsize = AtomicUsize::new(0);
extern "C" {
    fn flash_input_open(rate: i32) -> bool;
    fn flash_input_push(samples: *const f32, n: u32, stride: u32);
    fn flash_input_close();
    fn flash_input_stalled() -> bool;
    fn flash_playback(seconds: f64);
    fn flash_holding() -> bool;
}
#[no_mangle]
extern "C" fn flash_mic_allowed() {
    unreachable!()
}
#[no_mangle]
extern "C" fn flash_mic_rebuilt(live: bool, echo: bool) {
    APP.get().unwrap().capture_rebuilt(live, echo)
}
#[no_mangle]
unsafe extern "C" fn flash_sample(p: *const f32, n: usize, rate: i32) {
    assert!(n <= 4096);
    if let Some(app) = APP.get() {
        app.audio(std::slice::from_raw_parts(p, n), rate);
    }
    COUNT.fetch_add(1, Ordering::SeqCst);
}
struct Desk(mpsc::Sender<Value>);
impl Host for Desk {
    fn native(&self, _: Value) -> Result<Value> {
        Ok(json!(true))
    }
    fn emit(&self, e: Value) {
        let _ = self.0.send(e);
    }
    fn pcm(&self, _: &[f32]) -> f64 {
        panic!()
    }
}
fn main() {
    unsafe {
        for i in 0..1000 {
            assert!(flash_input_open(if i % 2 == 0 { 16000 } else { 48000 }));
            flash_input_push([0.; 64].as_ptr(), 64, 1);
            flash_input_close();
        }
        println!("1000 alternating ring lifecycles");
        assert!(flash_input_open(16000));
        // Silence is valid audio, render errors are not. No hardware involved.
        for _ in 0..24 {
            flash_input_push([0.; 1600].as_ptr(), 1600, 1);
            std::thread::sleep(Duration::from_millis(100));
            assert!(!flash_input_stalled());
        }
        for _ in 0..22 {
            flash_input_push([0.].as_ptr(), 1, 0);
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(flash_input_stalled());
        flash_input_push([0.; 1600].as_ptr(), 1600, 1);
        assert!(!flash_input_stalled());
        std::thread::sleep(Duration::from_millis(2100));
        assert!(flash_input_stalled());
        flash_input_close();
        assert!(!flash_input_stalled());
        println!("silent buffers, repeated render failures, resumed audio, missing callbacks and close passed");
        let recording = std::fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
        let speech: Vec<f32> = recording.chunks_exact(4)
            .map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect();
        for playing in [false, true, true] {
            assert!(flash_input_open(16000));
            flash_playback(if playing { 3. } else { 0. });
            flash_input_push(speech.as_ptr(), speech.len() as u32, 1);
            std::thread::sleep(Duration::from_millis(220));
            assert_eq!(flash_holding(), playing);
            flash_playback(0.);
            assert!(!flash_holding());
            flash_input_close();
        }
        println!("sustained voice holds playback only while active, hush clears it");
        let (tx, rx) = mpsc::channel();
        let app = APP.get_or_init(|| {
            Runtime::new(
                Arc::new(Desk(tx)),
                std::env::var_os("FLASH_MODELS").unwrap().into(),
            )
        });
        app.start_voice("listen".into());
        let next = || rx.recv_timeout(Duration::from_secs(20)).unwrap();
        while next()["value"]["ready"] != true {}
        assert!(flash_input_open(16000));
        let old = COUNT.load(Ordering::SeqCst);
        let buf = vec![0.; 131073];
        flash_input_push(buf.as_ptr(), 131073, 1);
        for _ in 0..1000 {
            if COUNT.load(Ordering::SeqCst) > old {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        flash_input_push(buf.as_ptr(), 8000, 1);
        while next()["kind"] != "missed" {}
        println!("overflow reached missed");
        let raw = std::fs::read(std::env::var_os("FLASH_STOP_PCM").unwrap()).unwrap();
        let pcm: Vec<f32> = raw
            .chunks_exact(4)
            .map(|x| f32::from_le_bytes(x.try_into().unwrap()))
            .collect();
        flash_input_push(pcm.as_ptr(), pcm.len() as u32, 1);
        flash_input_push(buf.as_ptr(), 16000, 1);
        loop {
            let e = next();
            if e["kind"] == "transcript" {
                assert_eq!(e["value"].as_str().unwrap().to_lowercase(), "stop");
                println!("{e}");
                break;
            }
        }
        flash_input_close();
    }
}

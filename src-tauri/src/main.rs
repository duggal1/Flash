#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use flash_engine::{
    runtime::{Host, Runtime},
    Request, Result,
};
use serde_json::{json, Value};
use std::{
    ffi::{c_char, CStr, CString},
    sync::{Arc, Condvar, Mutex, OnceLock},
};
use tauri::{Emitter, Manager};
static APP: OnceLock<Arc<Runtime>> = OnceLock::new();
static HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();
static STARTED: Mutex<bool> = Mutex::new(false);
static BOOT: Condvar = Condvar::new();
static TRANSFERS: Mutex<[Option<Value>; 2]> = Mutex::new([None, None]);
extern "C" {
    fn flash_call(ptr: *const c_char) -> *mut c_char;
    fn flash_release(ptr: *mut c_char);
    fn flash_play(ptr: *const f32, len: usize) -> bool;
}
#[path = "../../engine/examples/support/cases.rs"]
mod cases;
mod prewarm;
struct Events;
impl Events {
    fn emit(&self, name: &str, value: Value) -> Result<()> {
        HANDLE
            .get()
            .ok_or("App is dormant")?
            .emit(name, value)
            .map_err(|e| e.to_string())
    }
}
struct Mac(Events);
// Diagnostics count callbacks only. Samples are never retained or dispatched.
static PROBE: OnceLock<Mutex<(u64, f64, f64, f64)>> = OnceLock::new();
static LAUNCHED: OnceLock<std::time::Instant> = OnceLock::new();
impl Host for Mac {
    fn emit(&self, v: Value) {
        if v["kind"] == "prepared" || (v["kind"] == "speak" && v["value"]["ready"] == true) {
            if HANDLE.get().is_none() {
                eprintln!(
                    "{}",
                    json!({"prewarmed":if v["kind"]=="speak"{json!("Piper")}else{v["value"].clone()},"ms":LAUNCHED.get().unwrap().elapsed().as_secs_f64()*1000.0})
                );
            }
            if v["kind"] == "prepared" {
                return;
            }
        }
        if v["kind"] == "capture" {
            drop(
                BOOT.wait_while(STARTED.lock().unwrap(), |started| !*started)
                    .unwrap(),
            );
            return;
        }
        if matches!(v["kind"].as_str(), Some("listen" | "speak")) {
            let started = STARTED.lock().unwrap();
            if !*started {
                let slot = usize::from(v["kind"] == "speak");
                if v["value"]["ready"] == true {
                    // Model I/O overlaps WebKit. Capture waits for the saved preferences and event subscribers.
                    drop(BOOT.wait_while(started, |ready| !*ready).unwrap());
                } else {
                    TRANSFERS.lock().unwrap()[slot] = Some(v);
                    return;
                }
            }
        }
        if HANDLE.get().is_none() {
            eprintln!("Dormant model event {v}");
            return;
        }
        // The native pill consumes levels. Keep them off the WebKit bus.
        let _ = call(json!({"cmd":"event","event":v}));
        if !matches!(
            v["kind"].as_str(),
            Some("delta" | "partial" | "level" | "transcript" | "status")
        ) {
            let _ = self.0.emit("flash", v);
        }
    }
    fn native(&self, cmd: Value) -> Result<Value> {
        if HANDLE.get().is_none() {
            return Err("Desktop inactive".into());
        }
        call(cmd)
    }
    fn pcm(&self, x: &[f32]) -> bool {
        unsafe { flash_play(x.as_ptr(), x.len()) }
    }
}
fn call(cmd: Value) -> Result<Value> {
    let input = CString::new(cmd.to_string()).map_err(|e| e.to_string())?;
    // Swift returns an independent strdup buffer, released on every parse path.
    unsafe {
        let ptr = flash_call(input.as_ptr());
        if ptr.is_null() {
            return Err("Native bridge failed".into());
        }
        let parsed = serde_json::from_slice::<Value>(CStr::from_ptr(ptr).to_bytes());
        flash_release(ptr);
        let data = parsed.map_err(|e| e.to_string())?;
        if let Some(e) = data["failure"].as_str() {
            return Err(e.into());
        }
        Ok(data)
    }
}
#[no_mangle]
pub extern "C" fn flash_open() {
    if let Some(h) = HANDLE.get() {
        if let Some(w) = h.get_webview_window("main") {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
            let _ = w.emit("visibility", true);
        }
    }
}
#[no_mangle]
pub extern "C" fn flash_cancel(id: i64) {
    if id > 0 {
        if let Some(app) = APP.get() {
            let app = app.clone();
            std::thread::spawn(move || app.stop(Some(id as u64)));
        }
    }
}
#[no_mangle]
pub extern "C" fn flash_stop() {
    if let Some(app) = APP.get() {
        let app = app.clone();
        std::thread::spawn(move || app.stop(None));
    }
}
#[no_mangle]
pub extern "C" fn flash_close() {
    if let Some(w) = HANDLE.get().and_then(|h| h.get_webview_window("main")) {
        let _ = w.emit("visibility", false);
        let _ = w.hide();
    }
}
#[no_mangle]
pub extern "C" fn flash_answer(grant: i64, allow: i32) {
    if let Some(app) = APP.get() {
        let _ = app.approve(grant as u64, allow == 1);
    }
}
#[no_mangle]
pub extern "C" fn flash_toggle() {
    if let Some(app) = APP.get() {
        let app = app.clone();
        std::thread::spawn(move || app.toggle());
    }
}
#[no_mangle]
pub extern "C" fn flash_mic_allowed() {
    if let Some(app) = APP.get() {
        let app = app.clone();
        std::thread::spawn(move || app.resume_after_grant());
    }
}
#[no_mangle]
pub unsafe extern "C" fn flash_sample(p: *const f32, n: usize, rate: i32) {
    if !p.is_null() && n <= 65536 {
        if let Some(app) = APP.get() {
            app.audio(std::slice::from_raw_parts(p, n), rate)
        } else if let Some(probe) = PROBE.get() {
            if n > 0 {
                let elapsed = LAUNCHED.get().unwrap().elapsed().as_secs_f64() * 1000.;
                let mut metrics = probe.lock().unwrap();
                if metrics.0 == 0 {
                    metrics.1 = elapsed;
                } else {
                    metrics.3 = metrics.3.max(elapsed - metrics.2);
                }
                metrics.2 = elapsed;
                metrics.0 += 1;
            }
        }
    }
}
fn state() -> Result<&'static Arc<Runtime>> {
    APP.get().ok_or("Still launching".into())
}
#[tauri::command]
fn boot(model: String) -> Result<Value> {
    let app = state()?;
    let mut started = STARTED.lock().unwrap();
    if !*started {
        *started = true;
        let name = app.restore();
        app.restore_event(&name);
        let _ = call(json!({"cmd":"start"}));
        for transfer in TRANSFERS
            .lock()
            .unwrap()
            .iter_mut()
            .filter_map(Option::take)
        {
            let _ = call(json!({"cmd":"event","event":transfer}));
            if let Some(handle) = HANDLE.get() {
                let _ = handle.emit("flash", transfer);
            }
        }
        BOOT.notify_all();
    }
    app.warm(model);
    call(json!({"cmd":"permissions"}))
}
#[tauri::command]
async fn submit(request: Request) -> Result<Vec<u64>> {
    state()?.submit(request)
}
#[tauri::command]
fn approve(grant: u64, allow: bool) -> Result<()> {
    state()?.approve(grant, allow)
}
#[tauri::command]
async fn stop(id: Option<u64>) -> Result<()> {
    state()?.stop(id);
    Ok(())
}
#[tauri::command]
async fn microphone(on: bool) -> Result<()> {
    state()?.microphone(on)
}
#[tauri::command]
async fn choose() -> Result<String> {
    state()?.choose()
}
#[tauri::command]
async fn settings(
    male: bool,
    sensitivity: u64,
    spoken: bool,
    color: String,
    motion: f64,
    model: String,
    personality: String,
    autostart: bool,
) -> Result<()> {
    state()?.configure(model, personality, autostart)?;
    state()?.settings(male, sensitivity, spoken);
    call(json!({"cmd":"appearance","color":color,"motion":motion}))?;
    Ok(())
}
#[tauri::command]
fn setup_action(name: String) -> Result<Value> {
    match name.as_str() {
        "forget" => {
            state()?.forget();
            Ok(Value::Null)
        }
        "proposals" => state()?.proposals(),
        "close" => {
            flash_close();
            Ok(Value::Null)
        }
        "quit" => {
            if let Some(h) = HANDLE.get() {
                h.exit(0)
            }
            Ok(Value::Null)
        }
        "permissions" | "access" | "reveal" | "microphone" => call(json!({"cmd":name})),
        "hush" => {
            state()?.hush();
            Ok(Value::Null)
        }
        _ => Err("Unknown settings action".into()),
    }
}
#[tauri::command]
async fn say(text: String) -> Result<()> {
    state()?.hear(&text)
}
// Keep the advisory lock open for the app lifetime. It also serializes model conversion.
static OWNER: OnceLock<std::fs::File> = OnceLock::new();
fn main() {
    if std::env::var_os("FLASH_HEADLESS_CASES").as_deref() == Some(std::ffi::OsStr::new("1")) {
        cases::run(|c| {
            if c["cmd"] == "direct"
                && matches!(
                    c["kind"].as_str(),
                    Some("web" | "chrome" | "gmail" | "github" | "youtube" | "google")
                )
            {
                Some(
                    call(json!({"cmd":"web_address","kind":c["kind"],"value":c["value"]}))
                        .expect("Known web destination"),
                )
            } else {
                None
            }
        });
        return;
    }
    let _ = LAUNCHED.set(std::time::Instant::now());
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-input")) {
        let probe = PROBE.get_or_init(|| Mutex::new((0, 0., 0., 0.)));
        let mut result = call(json!({"cmd":"check_input"})).expect("Input diagnostic failed");
        let (count, first, last, gap) = *probe.lock().unwrap();
        result["callbacks"] = json!(count);
        if count > 0 {
            result["first_ms"] = json!(first);
            result["last_ms"] = json!(last);
            result["max_gap_ms"] = json!(gap);
        }
        println!("{result}");
        if count < 2 || last - first < 950. || gap > 320. || !result["failure"].is_null() {
            std::process::exit(1)
        }
        return;
    }
    let root = prewarm::root().expect("No model directory");
    let flag = std::env::args_os().nth(1);
    let dormant = flag.as_deref() == Some(std::ffi::OsStr::new("--prewarm"));
    if flag.as_deref() == Some(std::ffi::OsStr::new("--probe-standby")) {
        prewarm::wake(&root, true).expect("No matching dormant Flash process");
        return;
    }
    let owner = match prewarm::acquire(&root) {
        Ok(lock) => lock,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
            if let Err(err) = prewarm::wake(&root, dormant) {
                eprintln!("Flash is already running ({err})");
            }
            return;
        }
        Err(e) => panic!("Cannot acquire model directory: {e}"),
    };
    let _ = OWNER.set(owner);
    let standby =
        dormant.then(|| prewarm::Standby::bind(&root).expect("Cannot create private wake socket"));
    let runtime = Runtime::new(Arc::new(Mac(Events)), root.clone());
    let _ = APP.set(runtime.clone());
    for role in ["listen", "speak"] {
        runtime.start_voice(role.into())
    }
    if let Some(standby) = standby {
        standby.wait().expect("Standby interrupted");
    }
    tauri::Builder::default()
        .setup(move |app| {
            if app.path().app_local_data_dir()?.join("Models-v1") != root {
                return Err("Unexpected model directory".into());
            }
            let _ = HANDLE.set(app.handle().clone());
            let _ = call(json!({"cmd":"permissions"}));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.emit("visibility", false);
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            boot,
            say,
            submit,
            approve,
            stop,
            microphone,
            settings,
            setup_action,
            choose
        ])
        .run(tauri::generate_context!())
        .expect("Flash could not start")
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod diagnostics;
use flash_engine::{
    brain::{Brain, CODEX},
    runtime::{Host, Runtime},
    Result,
};
use serde_json::{json, Value};
use std::{
    ffi::{c_char, CStr, CString},
    fs::{File, OpenOptions},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock},
};
use tauri::{Emitter, Manager};
static APP: OnceLock<Arc<Runtime>> = OnceLock::new();
static HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();
static STARTED: Mutex<bool> = Mutex::new(false);
static BOOT: Condvar = Condvar::new();
static TRANSFERS: Mutex<[Option<Value>; 4]> = Mutex::new([None, None, None, None]);
/// Set once the pill is up and the saved preferences are known. Never by WebKit.
static CAPTURE: Mutex<bool> = Mutex::new(false);
extern "C" {
    fn flash_call(ptr: *const c_char) -> *mut c_char;
    fn flash_release(ptr: *mut c_char);
    fn flash_play(ptr: *const f32, len: usize) -> f64;
}
#[cfg(feature = "trial")]
mod trial;

fn root() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(home.join("Library/Application Support/studio.flash.desktop/Models-v1"))
}
/// One Flash at a time. The lock lasts as long as the process.
fn acquire(root: &Path) -> std::io::Result<File> {
    extern "C" {
        fn flock(fd: i32, operation: i32) -> i32;
    }
    std::fs::create_dir_all(root)?;
    let lock = OpenOptions::new().create(true).write(true).truncate(false).mode(0o600).open(root.join(".owner"))?;
    if unsafe { flock(lock.as_raw_fd(), 2 | 4) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(lock)
}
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
        diagnostics::event(&v);
        #[cfg(feature = "trial")]
        trial::event(&v);
        if v["kind"] == "prepared" || v["kind"] == "timing" {
            return;
        }
        if v["kind"] == "capture" {
            drop(
                BOOT.wait_while(CAPTURE.lock().unwrap(), |open| !*open)
                    .unwrap(),
            );
            return;
        }
        if let Some(slot) = ["listen", "speak", "mic", "brain"].iter().position(|k| v["kind"] == *k) {
            // Settings subscribes late and replays the latest state. Nothing waits for it.
            if !*STARTED.lock().unwrap() {
                TRANSFERS.lock().unwrap()[slot] = Some(v.clone());
                if HANDLE.get().is_none() {
                    return;
                }
            }
        }
        if HANDLE.get().is_none() {
            return;
        }
        // The native pill consumes levels. Keep them off the WebKit bus.
        let _ = call(json!({"cmd":"event","event":v}));
        if !matches!(
            v["kind"].as_str(),
            Some("delta" | "partial" | "level" | "transcript" | "status" | "step" | "timing")
        ) {
            let _ = self.0.emit("flash", v);
        }
    }
    fn native(&self, cmd: Value) -> Result<Value> {
        if HANDLE.get().is_none() {
            return Err("Desktop inactive".into());
        }
        if cmd["cmd"] == "disk" {
            let status = call(json!({"cmd":"permissions","only":"disk"}))?;
            if status["disk"] == "detected" { return Ok(status); }
        }
        if matches!(cmd["cmd"].as_str(), Some("disk" | "everything")) {
            flash_open();
            self.0.emit("permission_setup", cmd["cmd"].clone())?;
        }
        call(cmd)
    }
    fn pcm(&self, x: &[f32]) -> f64 {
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
pub extern "C" fn flash_mic_rebuilt(live: bool, echo: bool) {
    if let Some(app) = APP.get() {
        app.capture_rebuilt(live, echo);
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
/// The Mac's own sound, from the system audio tap.
#[no_mangle]
pub unsafe extern "C" fn flash_sound(p: *const f32, n: usize, rate: i32) {
    if !p.is_null() && n <= 65536 {
        if let Some(app) = APP.get() {
            app.sound(std::slice::from_raw_parts(p, n), rate)
        }
    }
}
fn state() -> Result<&'static Arc<Runtime>> {
    APP.get().ok_or("Still launching".into())
}
#[tauri::command]
fn boot() -> Result<Value> {
    let app = state()?;
    let mut started = STARTED.lock().unwrap();
    if !*started {
        *started = true;
        app.restore();
        for transfer in TRANSFERS
            .lock()
            .unwrap()
            .iter_mut()
            .filter_map(Option::take)
        {
            if let Some(handle) = HANDLE.get() {
                let _ = handle.emit("flash", transfer);
            }
        }
        allow_capture();
        let mut status = call(json!({"cmd":"permissions"}))?;
        diagnostics::record(0, "permission_check", &status);
        if std::env::args_os().any(|arg| arg == "--request-permissions") {
            status["requestPermissions"] = json!(true);
        }
        return Ok(status);
    }
    call(json!({"cmd":"permissions"}))
}
#[tauri::command]
async fn microphone(on: bool) -> Result<()> {
    state()?.microphone(on)
}
/// An empty name stops the sample that is playing.
#[tauri::command]
async fn preview_voice(voice: String) -> Result<()> {
    let app = state()?;
    if voice.is_empty() {
        app.hush();
        return Ok(());
    }
    app.preview(&voice)
}
#[tauri::command]
async fn review_action(operation: String, request: Option<String>) -> Result<Value> {
    let app = state()?.clone();
    tauri::async_runtime::spawn_blocking(move || match operation.as_str() {
        "open" => app.enter_review(),
        "snapshot" => app.review_snapshot(),
        "ask" => app.review_text(request.as_deref().unwrap_or_default()).map(|_| Value::Null),
        "stop" if app.reviewing() => { app.stop(None); Ok(Value::Null) }
        "clear" => app.clear_reviews().map(|_| Value::Null),
        "close" => { app.close_review(); Ok(Value::Null) }
        _ => Err("Unknown or inactive review command.".into()),
    }).await.map_err(|_| "The review command stopped.".to_string())?
}

#[tauri::command]
async fn choose() -> Result<String> {
    state()?.choose()
}
#[tauri::command]
async fn settings(
    voice: String,
    sensitivity: u64,
    speed: u64,
    spoken: bool,
    color: String,
    motion: f64,
    model: String,
    personality: String,
    autostart: bool,
    mac_sound: Option<bool>,
) -> Result<()> {
    let mac_sound = mac_sound.unwrap_or(false);
    let saved = json!({"voice":voice,"sensitivity":sensitivity,"speed":speed,"spoken":spoken,"color":color,"motion":motion,
        "model":model,"personality":personality,"autostart":autostart,"mac_sound":mac_sound});
    flash_engine::trace::note("settings", saved.clone());
    let app = state()?;
    if app.configure(model, personality, autostart)? { app.warm(); }
    state()?.settings(&voice, sensitivity, spoken)?;
    call(json!({"cmd":"appearance","color":color,"motion":motion}))?;
    call(json!({"cmd":"speed","value":speed}))?;
    // Opt-in only. A refusal, such as Screen Recording being off, is shown in settings.
    let heard = state()?.mac_sound(mac_sound);
    // The next launch reads this before any window exists.
    let path = root().ok_or("No home folder")?.join("preferences.json");
    let part = path.with_extension("part");
    std::fs::write(&part, saved.to_string())
        .and_then(|_| std::fs::rename(part, path))
        .map_err(|e| e.to_string())?;
    heard
}
/// The flight recorder. Without a value it only says whether it is on.
#[tauri::command]
async fn recording(on: Option<bool>) -> Result<bool> {
    state()?.recording(on)
}
fn allow_capture() {
    *CAPTURE.lock().unwrap() = true;
    BOOT.notify_all();
}
/// Apply the last saved preferences. Nothing before the first setup has saved any.
fn preload(brain: &Brain, root: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(root.join("preferences.json")).ok()?;
    let mut p: Value = serde_json::from_str(&text).ok()?;
    if p["model"].is_null() || p["model"] == "auto" { p["model"] = json!(CODEX); }
    brain.configure(p["model"].as_str()?, p["personality"].as_str()?).ok()?;
    Some(p)
}

#[tauri::command]
fn current_planner() -> Result<&'static str> {
    Ok(state()?.planner())
}
/// The Flash tile in setup, where AppKit takes the press and drags the app itself.
#[tauri::command]
fn grip(rect: Option<Vec<f64>>, owner: String) -> Result<Value> {
    call(json!({"cmd":"grip","rect":rect,"owner":owner}))
}
#[tauri::command]
async fn setup_action(name: String) -> Result<Value> {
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
                diagnostics::record(0, "settings_quit", &Value::Null);
                h.exit(0)
            }
            Ok(Value::Null)
        }
        "history" => Ok(json!(state()?.recent_history()?)),
        "recordings" => {
            let folder = root().ok_or("No home folder")?.join("recordings");
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            call(json!({"cmd":"folder","path":folder}))
        }
        "memory" => {
            let [facts, journal] = state()?.memory_files();
            std::process::Command::new("/usr/bin/open").arg("-t").args([facts, journal]).spawn().map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "everything" | "disk" => {
            // Explicit Settings actions can always reopen the user-facing guide.
            state()?.request_setup(name == "everything");
            call(json!({"cmd":name}))
        }
        "permissions" | "access" | "screen" | "microphone" | "install" => call(json!({"cmd":name})),
        "hush" => {
            state()?.hush();
            Ok(Value::Null)
        }
        _ => Err("Unknown settings action".into()),
    }
}
// Keep the advisory lock open for the app lifetime. It also serializes model conversion.
static OWNER: OnceLock<File> = OnceLock::new();
fn main() {
    let _ = LAUNCHED.set(std::time::Instant::now());
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-input")) {
        let probe = PROBE.get_or_init(|| Mutex::new((0, 0., 0., 0.)));
        let mut result = call(json!({"cmd":"check_input"}))
            .unwrap_or_else(|error| json!({"failure":error}));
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
    let root = root().expect("No home folder");
    let owner = match acquire(&root) {
        Ok(lock) => lock,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return eprintln!("Flash is already running"),
        Err(e) => panic!("Cannot use the model folder: {e}"),
    };
    let _ = OWNER.set(owner);
    let interrupted = diagnostics::start(&root);
    let brain = Arc::new(Brain::default());
    let saved = preload(&brain, &root);
    brain.maintain();
    let runtime = Runtime::with_brain(Arc::new(Mac(Events)), root.clone(), brain);
    let _ = APP.set(runtime.clone());
    let saved = saved.filter(|p| {
        flash_engine::trace::note("settings", (*p).clone());
        let (Some(voice), Some(sensitivity), Some(spoken), Some(autostart)) =
            (p["voice"].as_str(), p["sensitivity"].as_u64(), p["spoken"].as_bool(), p["autostart"].as_bool()) else { return false };
        runtime.settings(voice, sensitivity, spoken).is_ok()
            && runtime.configure(runtime.planner().into(), p["personality"].as_str().unwrap_or_default().into(), autostart).is_ok()
    });
    if saved.is_some() { runtime.warm(); }
    for role in ["listen", "speak"] {
        runtime.start_voice(role.into())
    }
    let desktop = tauri::Builder::default()
        .setup(move |app| {
            if app.path().app_local_data_dir()?.join("Models-v1") != root {
                return Err("Unexpected model directory".into());
            }
            tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?.build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.emit("visibility", false);
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![recording, 
            boot,
            current_planner,
            microphone,
            settings,
            setup_action,
            grip,
            preview_voice,
            review_action,
            choose
        ])
        .build(tauri::generate_context!())
        .expect("Flash could not start");
    // Tauri runs `setup` only once the event loop is ready. The microphone opens before that,
    // and every native call is refused as inactive until this handle exists.
    let _ = HANDLE.set(desktop.handle().clone());
    // Tao owns NSApplication now. Present before its Ready event and WebKit setup.
    call(json!({"cmd":"start"})).expect("Flash could not present the pill");
    if interrupted > 0 {
        let message = format!("Flash closed with {interrupted} unfinished task(s). No actions were replayed.");
        Mac(Events).emit(json!({"id":0,"kind":"notice","value":message}));
    }
    // Returning users are listening before WebKit starts. First use waits for setup.
    if let Some(p) = saved {
        let _ = call(json!({"cmd":"appearance","color":p["color"],"motion":p["motion"]}));
        let _ = call(json!({"cmd":"speed","value":p["speed"]}));
        if p["mac_sound"] == true {
            let _ = runtime.mac_sound(true);
        }
        allow_capture();
    }
    #[cfg(feature = "trial")]
    trial::start(runtime);
    desktop.run(|_, event| {
        match &event {
            tauri::RunEvent::ExitRequested { code, .. } => diagnostics::record(0, "exit_requested", &json!({"code":code})),
            tauri::RunEvent::Exit => {
                diagnostics::record(0, "exit", &Value::Null);
                flash_engine::trace::stop();
            }
            _ => {}
        }
        // Opening Flash again shows its window.
        if let tauri::RunEvent::Reopen { .. } = event {
            flash_open();
        }
    });
}

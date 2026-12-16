//! Capture health is independent of decoder throughput and model startup.
use super::*;

pub(super) struct Input {
    pub frames: SyncSender<Frame>,
    pub heartbeat: SyncSender<(u64, bool)>,
}

impl Runtime {
    pub(super) fn monitor(self: &Arc<Self>, rx: mpsc::Receiver<(u64, bool)>) {
        let weak = Arc::downgrade(self);
        thread::spawn(move || {
            let mut route = 0;
            let mut live = false;
            let mut attempts = 0;
            loop {
                let deadline = Duration::from_millis(if live { 320 } else { 1200 });
                let signal = rx.recv_timeout(deadline);
                let Some(app) = weak.upgrade() else { break };
                match signal {
                    Ok((generation, sampled)) => {
                        if generation != app.route.load(Ordering::Acquire) {
                            continue;
                        }
                        if generation != route {
                            route = generation;
                            live = false;
                            attempts = 0;
                        }
                        if sampled && !live {
                            let _gate = app.capture_lock.lock().unwrap();
                            if generation == app.route.load(Ordering::Acquire)
                                && app.mic.load(Ordering::Acquire)
                            {
                                live = true;
                                attempts = 0;
                                app.emit(0, "mic", true);
                            }
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let _gate = app.capture_lock.lock().unwrap();
                        if route != app.route.load(Ordering::Acquire)
                            || !app.listening_wanted.load(Ordering::Acquire)
                            || (!app.mic.load(Ordering::Acquire) && attempts == 0)
                        {
                            continue;
                        }
                        live = false;
                        if attempts >= 3 {
                            if let Err(error) = app.set_capture(false) {
                                app.emit(0, "error", error)
                            }
                            app.emit(0,"error","No microphone samples. Check the input device and restart listening.");
                            attempts = 0;
                            continue;
                        }
                        app.emit(0, "mic", false);
                        app.emit(0, "notice", "Microphone disconnected. Reconnecting…");
                        attempts += 1;
                        // Preserve complete queued commands, but change the route tag.
                        // A partial command can never cross a restart or a mute.
                        app.mic.store(false, Ordering::Release);
                        route = app.route.fetch_add(1, Ordering::AcqRel) + 1;
                        match app.host.native(json!({"cmd":"mic","on":true})) {
                            Ok(_) => app.mic.store(true, Ordering::Release),
                            Err(error) => app.emit(0, "error", error),
                        }
                    }
                }
            }
        });
    }
}

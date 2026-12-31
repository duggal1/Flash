//! Explicit review mode has its own planner history and no access to desktop actions.
use super::*;
use std::sync::atomic::AtomicBool;
#[path = "review_worker.rs"]
mod transport;
use transport::Worker;

pub(super) struct Reviews {
    worker: Worker,
    _privacy: crate::trace::PrivateReview,
    planner: Arc<brain::Brain>,
    closed: AtomicBool,
    latest: AtomicU64,
    // Plans commit in request order. Browser work proceeds independently.
    queue: Mutex<VecDeque<u64>>,
    changed: Condvar,
}

/// Ends even when an utterance is muted, lost or discarded as echo.
pub(super) struct ReviewSpeech(std::sync::Weak<Reviews>);
impl Drop for ReviewSpeech {
    fn drop(&mut self) {
        if let Some(r) = self.0.upgrade() {
            r.worker.notify(0, "resume");
            r.changed.notify_all();
        }
    }
}
impl Reviews {
    pub(super) fn speaking(self: &Arc<Self>) -> ReviewSpeech {
        self.worker.notify(0, "hold");
        ReviewSpeech(Arc::downgrade(self))
    }
    pub(super) fn configure(&self, model: &str) -> Result<()> {
        if self.planner.configure(model, "")? {
            self.planner.prepare(1);
        }
        Ok(())
    }
    fn remove(&self, id: u64) {
        let mut queue = self.queue.lock().unwrap();
        if let Some(index) = queue.iter().position(|&n| n == id) {
            queue.remove(index);
            self.worker.notify(id, "resume");
        }
        self.changed.notify_all();
    }
    pub(super) fn cancel(&self, id: Option<u64>) {
        self.worker.cancel(id.unwrap_or(0));
        self.changed.notify_all();
    }
}

impl Runtime {
    pub fn reviewing(&self) -> bool {
        self.review_mode.load(Ordering::Acquire)
    }

    /// Interactive startup returns once the project has been validated. Browser
    /// and planner preparation do not hold the audio thread or the settings UI.
    pub fn enter_review(self: &Arc<Self>) -> Result<Value> {
        self.begin_review(None)
    }

    /// Tests can require a real rehearsal or an unrehearsed connection.
    pub fn open_review(self: &Arc<Self>, warm: bool) -> Result<Value> {
        self.begin_review(Some(warm))
    }

    fn begin_review(self: &Arc<Self>, mode: Option<bool>) -> Result<Value> {
        let _transition = self.review_lifecycle.lock().unwrap();
        let current = self.reviews.lock().unwrap().clone();
        if let Some(r) = current {
            return r.worker.call("snapshot");
        }
        let project = self
            .project
            .lock()
            .unwrap()
            .clone()
            .ok_or("Choose a code folder first.")?;
        let generation = {
            let jobs = self.jobs.lock().unwrap();
            if self.dictating.load(Ordering::Acquire)
                || self.paused.load(Ordering::Acquire)
                || !jobs.is_empty()
                || self.question.lock().unwrap().is_some()
            {
                return Err(
                    "Finish the current task or dictation and resume commands before review."
                        .into(),
                );
            }
            self.review_mode.store(true, Ordering::Release);
            self.stops.fetch_add(1, Ordering::AcqRel) + 1
        };
        let privacy = crate::trace::PrivateReview::begin();
        self.hush();
        self.last_said.lock().unwrap().take();
        let _ = self.host.native(json!({"cmd":"halt","revision":self.next_activity()}));
        let start = || -> Result<Value> {
            let worker = Worker::launch(&self.root, &project)?;
            let planner = Arc::new(brain::Brain::for_reviews());
            planner.configure(self.planner(), "")?;
            let snapshot = match mode {
                Some(warm) => {
                    let brain = planner.clone();
                    let prepare =
                        thread::spawn(move || if warm { brain.warm() } else { brain.connect() });
                    let state = worker.call(if warm { "ready" } else { "open" })?;
                    prepare.join().map_err(|_| "Review startup stopped.")??;
                    state
                }
                None => {
                    let state = worker.call("open")?;
                    planner.prepare(1);
                    planner.maintain();
                    state
                }
            };
            if self.stops.load(Ordering::Acquire) != generation {
                return Err("Stopped".into());
            }
            let active = Arc::new(Reviews {
                worker,
                planner,
                _privacy: privacy,
                closed: AtomicBool::new(false),
                latest: AtomicU64::new(0),
                queue: Mutex::default(),
                changed: Condvar::new(),
            });
            *self.reviews.lock().unwrap() = Some(active);
            self.emit(0, "review_mode", true);
            Ok(snapshot)
        };
        let result = start();
        if result.is_err() {
            self.stops.fetch_add(1, Ordering::AcqRel);
            self.review_mode.store(false, Ordering::Release);
            self.wake_tasks();
        }
        result
    }

    pub fn review_snapshot(&self) -> Result<Value> {
        let current = self.reviews.lock().unwrap().clone();
        match current {
            Some(r) => r.worker.call("snapshot"),
            None => Ok(Value::Null),
        }
    }
    pub fn clear_reviews(&self) -> Result<()> {
        if !self.jobs.lock().unwrap().is_empty() {
            return Err("Stop the review first.".into());
        }
        let current = self
            .reviews
            .lock()
            .unwrap()
            .clone()
            .ok_or("Review is closed.")?;
        current.worker.call("clear").map(|_| ())
    }
    pub fn close_review(&self) {
        let _transition = self.review_lifecycle.lock().unwrap();
        let active = self.reviews.lock().unwrap().take();
        if let Some(r) = active {
            r.closed.store(true, Ordering::Release);
            self.stops.fetch_add(1, Ordering::AcqRel);
            r.cancel(None);
            self.hush();
            let _ = r.worker.call("close");
            self.review_mode.store(false, Ordering::Release);
            self.wake_tasks();
            self.emit(0, "review_mode", false);
            drop(r);
        }
    }
    pub fn review_text(self: &Arc<Self>, text: &str) -> Result<u64> {
        let review = self
            .reviews
            .lock()
            .unwrap()
            .clone()
            .ok_or("Review is closed.")?;
        self.submit_review(review, text, self.stops.load(Ordering::Acquire))
    }

    pub(super) fn submit_review(
        self: &Arc<Self>,
        r: Arc<Reviews>,
        text: &str,
        generation: u64,
    ) -> Result<u64> {
        if text.trim().is_empty() || text.len() > 8192 {
            return Err("Invalid review request.".into());
        }
        let id = self.id();
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut queue = r.queue.lock().unwrap();
            if queue.len() >= 8 {
                return Err("Review has too many pending requests.".into());
            }
            if r.closed.load(Ordering::Acquire) || self.stops.load(Ordering::Acquire) != generation
            {
                return Err("Stopped".into());
            }
            let first = {
                let mut jobs = self.jobs.lock().unwrap();
                jobs.insert(id, stop.clone());
                (jobs.len() == 1).then(|| self.next_activity())
            };
            if let Some(revision) = first { self.working(true, revision); }
            r.worker.notify(id, "hold");
            queue.push_back(id);
            r.latest.store(id, Ordering::Release);
            self.hush();
        }
        let words = text.to_owned();
        let app = self.clone();
        self.emit(id, "begin", json!({"goal":words,"review_mode":true}));
        thread::spawn(move || {
            let cancelled = || {
                stop.load(Ordering::Acquire)
                    || r.closed.load(Ordering::Acquire)
                    || generation != app.stops.load(Ordering::Acquire)
            };
            let mut result = app.run_review(&r, id, &words, &cancelled);
            r.remove(id);
            let current = || r.latest.load(Ordering::Acquire) == id;
            let mut announce = current();
            // A correction can arrive while an independent visit is finishing.
            // Let the new plan commit before reading back the still-current rows.
            if let Ok(value) = &result {
                if value["checked"] == true {
                    let mut queue = r.queue.lock().unwrap();
                    while (!queue.is_empty()
                        || app
                            .partial_at
                            .lock()
                            .unwrap()
                            .is_some_and(|at| at.elapsed() < Duration::from_secs(2)))
                        && !cancelled()
                    {
                        queue = r
                            .changed
                            .wait_timeout(queue, Duration::from_millis(25))
                            .unwrap()
                            .0;
                    }
                    if !current() && !cancelled() {
                        let versions: Vec<_> = value["rows"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|row| json!({"key":row["key"],"version":row["version"]}))
                            .collect();
                        result =
                            r.worker
                                .wait(id, "report", Some(&json!(versions)), &cancelled, |_| {});
                    }
                    announce = queue.is_empty();
                }
            }
            if cancelled() {
                app.emit(id, "end", "Stopped");
            } else {
                match result {
                    Ok(value) if value["stopped"] == true => app.emit(id, "end", "Stopped"),
                    Ok(value) => {
                        let text = value["text"].as_str().unwrap_or_default();
                        if announce && !text.is_empty() {
                            let queue = r.queue.lock().unwrap();
                            if queue.is_empty() && !cancelled() {
                                app.emit(id, "delta", text);
                                app.speak(id, text);
                            }
                        }
                        app.emit(id, "review_result", &value);
                        let failed = value["rows"]
                            .as_array()
                            .is_some_and(|rows| rows.iter().any(|row| row["outcome"] == "failed"));
                        let status = if value["complete"] != true {
                            "Not finished"
                        } else if failed && value["checked"] == true {
                            "Issues found"
                        } else {
                            "Checked"
                        };
                        app.emit(id, "end", status);
                        if value["leave"] == true {
                            app.close_review();
                        }
                    }
                    Err(e) => {
                        if current() {
                            app.speak(id, &e);
                        }
                        app.emit(id, "error", e);
                    }
                }
            }
            let idle = {
                let mut jobs = app.jobs.lock().unwrap();
                jobs.remove(&id);
                jobs.is_empty().then(|| app.next_activity())
            };
            if let Some(revision) = idle { app.working(false, revision); }
        });
        Ok(id)
    }

    fn run_review(
        &self,
        r: &Reviews,
        id: u64,
        words: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Value> {
        let start = Instant::now();
        let mut queue = r.queue.lock().unwrap();
        while queue.front() != Some(&id) {
            if cancelled() {
                return Err("Stopped".into());
            }
            queue = r
                .changed
                .wait_timeout(queue, Duration::from_millis(50))
                .unwrap()
                .0;
        }
        drop(queue);
        let mut available = r.worker.call("context")?;
        let mut context = available["context"].take();
        context["request"] = json!(words);
        let mut mind = r.planner.mind();
        let mut plan = String::new();
        let mut first = None;
        let ok = r
            .planner
            .ask(&mut mind, &context.to_string(), None, cancelled, &mut |s| {
                first.get_or_insert(start.elapsed().as_millis() as u64);
                plan.push_str(s);
            })?;
        if !ok || cancelled() {
            return Err("Stopped".into());
        }
        let decision = serde_json::from_str::<Value>(&plan)
            .map_err(|_| "The planner did not return a review decision.")?;
        if !decision.is_object() {
            return Err("Invalid review decision.".into());
        }
        let plan_ms = start.elapsed().as_millis() as u64;
        let metrics = mind.metrics();
        r.planner.release(mind);
        self.emit(
            id,
            "timing",
            json!({"review":true,"warm":metrics["warm"],"first_ms":first,"reply_ms":plan_ms,
                "resolved":metrics["resolved"],"usage":metrics["usage"]}),
        );
        self.emit(id, "review_plan", &decision);
        let packet = json!({"plan":decision,"seen":available["seen"]});
        let result = r.worker.wait(id, "execute", Some(&packet), cancelled, |v| {
            match v["event"].as_str() {
                Some("started") => {
                    r.remove(id);
                    if let Some(text) = v["value"]["text"].as_str() {
                        self.emit(id, "status", text);
                        self.emit(id, "review_started", &v["value"]);
                        if r.latest.load(Ordering::Acquire) == id {
                            self.enqueue(id, text, true);
                        }
                    }
                }
                Some("observed") => self.emit(id, "review_observed", &v["value"]),
                Some("write") => self.emit(id, "review_write", &v["value"]),
                Some("barrier") => self.emit(id, "review_barrier", &v["value"]),
                _ => {}
            }
        });
        self.emit(
            id,
            "timing",
            json!({"review":true,"total_ms":start.elapsed().as_millis() as u64}),
        );
        result
    }
}

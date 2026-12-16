//! Voice and text share one dispatcher. The recognizer never waits on the network.
use super::*;
impl Runtime {
    pub fn restore_event(&self, name: &str) {
        self.emit(0, "project", name)
    }
    pub fn configure(&self, model: String, personality: String, autostart: bool) -> Result<()> {
        let test = Request {
            model: model.clone(),
            personality: personality.clone(),
            goal: "configuration".into(),
            mode: Mode::Chat,
            agents: 1,
            context: vec![],
            speak: true,
        };
        test.validate()?;
        *self.prefs.lock().unwrap() = (model, personality);
        if !self.configured.swap(true, Ordering::AcqRel) || self.listener.lock().unwrap().is_none()
        {
            self.listening_wanted.store(autostart, Ordering::Release)
        }
        Ok(())
    }
    pub fn toggle(&self) {
        if let Err(e) = self.microphone(!self.mic.load(Ordering::Acquire)) {
            self.notice(&e)
        }
    }
    pub fn resume_after_grant(&self) {
        let _guard = self.capture_lock.lock().unwrap();
        if self.listening_wanted.load(Ordering::Acquire) && !self.mic.load(Ordering::Acquire) {
            if let Err(e) = self.set_capture(true) {
                self.notice(&e)
            }
        }
    }
    pub fn restore(&self) -> String {
        let path = std::fs::read_to_string(self.root.join("trusted-folder"))
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
        let name = path
            .as_ref()
            .and_then(|p| p.file_name())
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        *self.project.lock().unwrap() = path;
        name
    }
    pub fn forget(&self) {
        *self.project.lock().unwrap() = None;
        let _ = std::fs::remove_file(self.root.join("trusted-folder"));
    }
    pub fn proposals(&self) -> Result<Value> {
        let dir = self.root.join("Proposals");
        if !dir.is_dir() {
            return Err("No proposals yet.".into());
        }
        self.host.native(json!({"cmd":"folder","path":dir}))
    }
    fn voice_note(&self, id: u64, text: &str) {
        if !self.spoken.load(Ordering::Acquire) {
            return;
        }
        let epoch = self.epoch.load(Ordering::Acquire);
        if let Some(tx) = self.speaker.lock().unwrap().as_ref() {
            let chars: Vec<_> = text.chars().take(3000).collect();
            for part in chars.chunks(220) {
                if tx
                    .try_send(Phrase {
                        task: id,
                        epoch,
                        words: part.iter().collect(),
                    })
                    .is_err()
                {
                    break;
                }
            }
        }
    }
    pub(super) fn notice(&self, text: &str) {
        self.emit(0, "notice", text);
        self.voice_note(0, text)
    }
    pub(super) fn complete(&self, id: u64, stop: &AtomicBool, result: Result<String>) {
        if stop.load(Ordering::Acquire) {
            self.emit(id, "end", "Stopped")
        } else {
            match result {
                Ok(s) => {
                    self.emit(id, "end", &s);
                    if !matches!(
                        s.as_str(),
                        "Answered"
                            | "Inserted"
                            | "Key sent"
                            | "Launch requested"
                            | "Opened destination"
                    ) {
                        self.voice_note(id, &format!("Task {id}. {s}"))
                    }
                }
                Err(e) => {
                    self.emit(id, "error", &e);
                    self.voice_note(id, &format!("Task {id}. {e}"))
                }
            }
        }
        self.jobs.finish(id)
    }
    pub(super) fn review(&self, id: u64, preview: &str, stop: &AtomicBool) -> bool {
        if stop.load(Ordering::Acquire) {
            return false;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let grant = self.id();
        self.pending
            .lock()
            .unwrap()
            .insert(grant, (Instant::now(), tx));
        self.status(id, "Waiting for review");
        self.emit(id, "review", json!({"grant":grant,"preview":preview}));
        let digits = grant
            .to_string()
            .chars()
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        if preview.chars().count() <= 360 {
            self.voice_note(id,&format!("Task {id}. {preview}. Review number {digits}. Say approve or reject. Include the number if there are multiple reviews."));
        } else {
            self.voice_note(id, "Long review. Check the full action on the review card.");
        }
        let start = Instant::now();
        let allow = loop {
            if stop.load(Ordering::Acquire) || start.elapsed().as_secs() >= 45 {
                break false;
            }
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(a) => break a,
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                _ => break false,
            }
        };
        self.pending.lock().unwrap().remove(&grant);
        self.emit(id, "dismiss", grant);
        allow
    }
    fn schedule(self: &Arc<Self>, kind: &str, value: String) -> Result<()> {
        let id = self.id();
        let flag = self.jobs.reserve(&[id])?.remove(0);
        self.emit(
            id,
            "begin",
            json!({"mode":"control","goal":if kind=="type"{"Dictation"}else{kind}}),
        );
        if matches!(kind, "activate_label" | "point_label" | "focus_label") {
            let app = self.clone();
            let kind = kind.to_owned();
            thread::spawn(move || {
                let result = app.labeled(id, &flag, &kind, &value);
                app.complete(id, &flag, result)
            });
        } else if ["press", "point", "focus"].contains(&kind) {
            let kind = kind.to_string();
            let app = self.clone();
            let cached = self.numbered.lock().unwrap().take();
            thread::spawn(move || {
                let result = (|| {
                    let (scene, created) = cached.ok_or("Say show numbers first.")?;
                    if created.elapsed().as_secs() > 25 {
                        return Err("Numbers expired. Say show numbers again.".into());
                    }
                    let n = value.parse::<u32>().map_err(|_| "Invalid number")?;
                    let target = scene
                        .targets
                        .iter()
                        .find(|t| {
                            t.id == n && !matches!(t.role.as_str(), "AXStaticText" | "AXHeading")
                        })
                        .ok_or("Number missing")?;
                    let action = match kind.as_str() {
                        "press" => Action::Press { id: n },
                        "focus" => Action::Focus { id: n },
                        _ => Action::Point { id: n },
                    };
                    let preview = format!(
                        "{} number {n}. {}. {} in {}",
                        kind, target.role, target.label, scene.app
                    );
                    let permit = Permit::new(action, scene);
                    if kind == "press" && !app.review(id, &preview, &flag) {
                        return Ok("Cancelled".into());
                    }
                    let _guard = app.lease.lock().unwrap();
                    let res = permit.commit(&flag, |op, ticket| {
                        app.host
                            .native(json!({"cmd":"apply","action":op,"ticket":ticket}))
                    })?;
                    Ok(res["note"].as_str().unwrap_or("Check control").into())
                })();
                let _ = app.host.native(json!({"cmd":"clear_numbers"}));
                app.complete(id, &flag, result);
            });
        } else if kind == "terminal"
            || kind == "key" && ["enter", "delete", "undo", "redo"].contains(&value.as_str())
        {
            let app = self.clone();
            let kind = kind.to_string();
            thread::spawn(move || {
                let result = (|| {
                    let s = app.host.native(json!({"cmd":"focus"}))?;
                    if !app.review(
                        id,
                        &format!(
                            "Input {value} in {}",
                            s["name"].as_str().unwrap_or("this window")
                        ),
                        &flag,
                    ) {
                        return Ok("Cancelled".into());
                    }
                    let _guard = app.lease.lock().unwrap();
                    if flag.load(Ordering::Acquire) {
                        return Err("Stopped".into());
                    }
                    let res = app.host.native(
                        json!({"cmd":"direct","kind":kind,"value":value,"focus":s["ticket"]}),
                    )?;
                    Ok(res.as_str().unwrap_or("Check result").into())
                })();
                app.complete(id, &flag, result);
            });
        } else if self
            .direct
            .try_send((id, flag, kind.into(), value))
            .is_err()
        {
            self.jobs.finish(id);
            self.emit(id, "error", "Input queue full");
            return Err("Input queue full".into());
        }
        Ok(())
    }
    pub(super) fn direct_action(
        &self,
        _id: u64,
        stop: &AtomicBool,
        kind: &str,
        value: &str,
    ) -> Result<String> {
        let _guard = self.lease.lock().unwrap();
        if stop.load(Ordering::Acquire) {
            return Err("Stopped".into());
        }
        if kind == "numbers" {
            let scene: Scene = serde_json::from_value(self.host.native(json!({"cmd":"numbers"}))?)
                .map_err(|e| e.to_string())?;
            if stop.load(Ordering::Acquire) {
                return Err("Stopped".into());
            }
            let brief = scene
                .targets
                .iter()
                .filter(|t| !matches!(t.role.as_str(), "AXStaticText" | "AXHeading"))
                .take(8)
                .map(|t| {
                    format!(
                        "{} {}",
                        t.id,
                        if t.label.is_empty() {
                            t.role.trim_start_matches("AX")
                        } else {
                            t.label.as_str()
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join(". ");
            *self.numbered.lock().unwrap() = Some((scene, Instant::now()));
            return Ok(if brief.is_empty() {
                "No numbered controls".into()
            } else {
                brief
            });
        }
        if kind == "clear_numbers" {
            self.numbered.lock().unwrap().take();
            self.host.native(json!({"cmd":kind}))?;
            return Ok("Hidden".into());
        }
        let r = self
            .host
            .native(json!({"cmd":"direct","kind":kind,"value":value}))?;
        Ok(r.as_str().unwrap_or("Check result").to_owned())
    }
    fn request(
        self: &Arc<Self>,
        mode: Mode,
        goal: String,
        agents: u8,
        prior: Option<String>,
    ) -> Result<()> {
        let (model, personality) = self.prefs.lock().unwrap().clone();
        let mut context = vec![];
        if matches!(mode, Mode::Route | Mode::Chat) {
            if let Some(prev) = prior {
                context.push(prev)
            } else {
                let ledger = self.ledger.lock().unwrap();
                for row in ledger
                    .iter()
                    .rev()
                    .filter(|r| {
                        matches!(r.mode, Mode::Route | Mode::Chat) && !r.reply.trim().is_empty()
                    })
                    .take(3)
                {
                    context.push(format!(
                        "{} — {}",
                        row.goal,
                        row.reply.chars().take(1400).collect::<String>()
                    ));
                }
                context.reverse()
            }
        }
        self.submit(Request {
            model,
            personality,
            mode,
            goal,
            agents,
            speak: true,
            context,
        })?;
        Ok(())
    }
    fn decide(&self, grant: u64, allow: bool, captured: Instant, unique: bool) -> Result<()> {
        let mut pending = self.pending.lock().unwrap();
        if unique && pending.len() != 1 {
            return Err("Say the review number.".into());
        }
        if !pending
            .get(&grant)
            .is_some_and(|(created, _)| *created <= captured)
        {
            return Err("Review changed. Please check it again.".into());
        }
        pending
            .remove(&grant)
            .ok_or("Review closed")?
            .1
            .try_send(allow)
            .map_err(|_| "Review closed".into())
    }
    fn preference(&self, command: &str) -> Result<()> {
        let (update, notice) = match command {
            "toggle_voice" => {
                let male = !self.male.fetch_xor(true, Ordering::AcqRel);
                (json!({"male":male}), "Voice changed".to_owned())
            }
            "speak" | "quiet" => {
                let spoken = command == "speak";
                self.spoken.store(spoken, Ordering::Release);
                if !spoken {
                    self.hush()
                }
                (
                    json!({"spoken":spoken}),
                    format!("Spoken replies {}", if spoken { "on" } else { "off" }),
                )
            }
            "more_sensitive" | "less_sensitive" => {
                let change = |level: u64| {
                    if command == "more_sensitive" {
                        (level + 10).min(100)
                    } else {
                        level.saturating_sub(10)
                    }
                };
                let mut old = self.sensitivity.load(Ordering::Acquire);
                let level = loop {
                    let next = change(old);
                    match self.sensitivity.compare_exchange_weak(
                        old,
                        next,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    ) {
                        Ok(_) => break next,
                        Err(current) => old = current,
                    }
                };
                (
                    json!({"sensitivity":level}),
                    format!("Microphone sensitivity {level} percent"),
                )
            }
            _ => return Err("Unknown voice setting".into()),
        };
        self.emit(0, "voice_setting", update);
        self.notice(&notice);
        Ok(())
    }
    pub(super) fn single_review(&self) -> Option<u64> {
        let pending = self.pending.lock().unwrap();
        if pending.len() == 1 {
            pending.keys().next().copied()
        } else {
            None
        }
    }
    pub fn hear(self: &Arc<Self>, text: &str) -> Result<()> {
        self.hear_with_review(text, self.single_review())
    }
    pub(super) fn hear_with_review(
        self: &Arc<Self>,
        text: &str,
        at_start: Option<u64>,
    ) -> Result<()> {
        self.hear_captured(text, at_start, Instant::now())
    }
    pub(super) fn hear_captured(
        self: &Arc<Self>,
        text: &str,
        at_start: Option<u64>,
        captured: Instant,
    ) -> Result<()> {
        if text.len() > 12000 {
            return Err("Request too long".into());
        }
        let cmd = commands::parse(
            text,
            self.dictating.load(Ordering::Acquire),
            self.paused.load(Ordering::Acquire),
        );
        use Command::*;
        match cmd{
   Ignore=>(),
   Stop(task)=>{self.stop(task);self.emit(0,"notice",task.map(|t|format!("Stop requested for task {t}")).unwrap_or("Stopped".into()))},
   Mute=>{self.microphone(false)?;self.emit(0,"notice","Microphone off")},
   Hush=>self.hush(),
   Pause|Wake=>{
    let paused=cmd==Pause;
    self.paused.store(paused,Ordering::Release);
    self.dictating.store(false,Ordering::Release);
    self.emit(0,"dictating",false);self.emit(0,"paused",paused);
    self.notice(if paused{"Commands paused. Microphone still on."}else{"Ready"})
   }
   Dictate(on)=>{self.dictating.store(on,Ordering::Release);self.emit(0,"dictating",on);self.notice(if on{"Dictation on"}else{"Dictation off"})}
   Settings(open)=>{self.host.native(json!({"cmd":if open{"settings"}else{"close"}}))?;}
   Project=>{let app=self.clone();thread::spawn(move||match app.choose(){Ok(name)=>{app.emit(0,"project",&name);app.notice(&format!("{name} selected"))},Err(e)=>app.notice(&e)});}
   Access=>{self.host.native(json!({"cmd":"access"}))?;}
   Help=>self.notice("Try open Chrome, search YouTube for a title, start dictation, read selection, list tasks or stop. Say new task between independent requests. Say mute microphone to close audio."),
   Review(allow,grant)=>{
    self.decide(grant,allow,captured,false)?;
   }
   Local(kind,value) if kind=="preference"=>self.preference(&value)?,
   Local(kind,decision) if kind=="review"=>{
    let grant=at_start.ok_or("Say approve or reject followed by the review number.")?;
    self.decide(grant,decision=="approve",captured,true)?;
   }
   Status=>{
    let mut entries=self.ledger.lock().unwrap().iter().filter(|r|r.running).map(|r|format!("Task {}. {}. {}.",r.id,r.goal.chars().take(70).collect::<String>(),r.status)).collect::<Vec<_>>();
    let reviews=self.pending.lock().unwrap().keys().copied().collect::<Vec<_>>();
    for grant in reviews{entries.push(format!("Review number {grant}."))}
    self.notice(if entries.is_empty(){"No active tasks.".to_owned()}else{entries.join(" ")}.as_str())
   }
   Repeat(task)=>{
    let reply=self.ledger.lock().unwrap().iter().rev().find(|r|task.is_none()||task==Some(r.id)).map(|r|if r.reply.is_empty(){r.status.clone()}else{r.reply.clone()}).ok_or("No matching task")?;
    self.notice(&reply)
   }
   Text(value)=>self.schedule("type",value)?,
   Local(kind,value) if kind=="follow"=>{
    let (id,line)=value.split_once(' ').ok_or("Say the task number and instruction.")?;
    let record=self.ledger.lock().unwrap().iter().find(|r|r.id.to_string()==id).map(|r|format!("Original request {}. Answer {}",r.goal,r.reply)).ok_or("No matching task.")?;
    self.request(Mode::Route,line.into(),1,Some(record))?
   }
   Local(kind,_) if kind=="proposals"=>{self.proposals()?;}
   Local(kind,_) if matches!(kind.as_str(),"reveal"|"microphone")=>{self.host.native(json!({"cmd":kind}))?;}
   Local(kind,value)=>self.schedule(&kind,value)?,
   Task(mode,goal,n)=>self.request(mode,goal,n,None)?,
   Free(s)=>{
    if let Some(launches)=commands::launches(&s){
        return self.launch_group(launches);
    }
    let parts=commands::split(&s);
    if parts.len()>1 && parts.iter().any(|part|match commands::parse(part,false,false){
        Review(..)=>true, Local(kind,_)=>kind=="review",_=>false
    }){return Err("Approve or reject a review in a separate command.".into())}
    if parts.len()>10{return Err("Ten goals per utterance".into())}
    if parts.len()==1{self.request(Mode::Route,s,1,None)?}else{
     for part in parts {
      if let Err(e)=self.hear(part){self.notice(&e)}
     }
    }
   }
  }
        Ok(())
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    struct Sealed;
    impl Host for Sealed {
        fn emit(&self, _: Value) {}
        fn native(&self, cmd: Value) -> Result<Value> {
            panic!("Unexpected desktop call {cmd}")
        }
        fn pcm(&self, _: &[f32]) -> bool {
            false
        }
    }
    #[test]
    fn an_embedded_approval_cannot_consume_an_existing_review() {
        let app = Runtime::new(Arc::new(Sealed), PathBuf::new());
        let (tx, rx) = mpsc::sync_channel(1);
        app.pending.lock().unwrap().insert(17, (Instant::now(), tx));
        let _ = app.hear("list tasks new task approve");
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }
    #[test]
    fn buffered_audio_cannot_approve_future_reviews() {
        let app = Runtime::new(Arc::new(Sealed), PathBuf::new());
        let captured = Instant::now() - Duration::from_millis(300);
        for phrase in ["approve", "approve 17", "reject", "reject 17"] {
            let (tx, rx) = mpsc::sync_channel(1);
            app.pending.lock().unwrap().insert(17, (Instant::now(), tx));
            assert!(app.hear_captured(phrase, Some(17), captured).is_err());
            assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
            app.hear(phrase).unwrap();
            assert_eq!(rx.try_recv(), Ok(phrase.starts_with("approve")));
        }
    }
    #[test]
    fn bare_decision_is_local_unique_and_single_use() {
        let app = Runtime::new(Arc::new(Sealed), PathBuf::new());
        for (word, expected) in [("Flash, approve.", true), ("Reject!", false)] {
            let (tx, rx) = mpsc::sync_channel(1);
            app.pending.lock().unwrap().insert(32, (Instant::now(), tx));
            app.hear(word).unwrap();
            assert_eq!(rx.try_recv(), Ok(expected));
            assert!(app.hear(word).is_err());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        app.pending.lock().unwrap().insert(17, (Instant::now(), tx));
        assert!(app.hear_with_review("approve", Some(16)).is_err());
        assert!(app.hear_with_review("approve", None).is_err());
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        app.pending.lock().unwrap().clear();
        for count in 2..=15 {
            let mut receivers = vec![];
            for grant in 1..=count {
                let (tx, rx) = mpsc::sync_channel(1);
                app.pending
                    .lock()
                    .unwrap()
                    .insert(grant, (Instant::now(), tx));
                receivers.push(rx);
            }
            assert!(app.hear("approve").is_err());
            assert!(app.hear("reject").is_err());
            assert!(receivers
                .iter()
                .all(|r| matches!(r.try_recv(), Err(mpsc::TryRecvError::Empty))));
            app.pending.lock().unwrap().clear();
        }
    }
}

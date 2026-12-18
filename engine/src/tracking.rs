//! A planner-issued, bounded visual operation. Reacquire after every click. Never replay coordinates.
use super::*;
use vision::Scene;

impl Runtime {
    pub(super) fn track(
        self: &Arc<Self>,
        id: u64,
        step: &Step,
        turn: &mut Turn,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<End> {
        let count = step.at[2] as usize;
        if !(2..=100).contains(&count) || turn.acted || !turn.controls.is_empty() {
            return Err("I couldn't verify the repeat count or target surface.".into());
        }
        let home = turn.window.ok_or("Missing window identity.")?;
        let original = turn.scene.take().ok_or("No current image for tracking.")?;
        let anchor = *original
            .regions
            .iter()
            .find(|r| r.contains(step.at[0], step.at[1]))
            .ok_or("I couldn't identify the marker.")?;
        let locate = |scene: &Scene| -> Result<Option<vision::Region>> {
            let mut found = scene.regions.iter().filter(|r| r.matches(&anchor));
            let first = found.next().copied();
            if found.next().is_some() {
                return Err("More than one object matches. I stopped.".into());
            }
            Ok(first)
        };
        locate(&original)?;
        let mut marker = anchor;
        let started = Instant::now();
        let mut last = started;
        for n in 0..count {
            if cancelled() {
                return Ok(End::Stopped);
            }
            if started.elapsed() > Duration::from_secs(20)
                || !self.others(id).is_empty()
                || self.moved(id) != turn.layout
            {
                return Err(format!("I stopped after {n} verified clicks because the workspace changed or tracking expired."));
            }
            let x = marker.x as f64;
            let y = marker.y as f64;
            self.grab(id)?;
            let sent = (|| -> Result<()> {
                if cancelled() {
                    return Err("Stopped".into());
                }
                let spot = self.host.native(json!({"cmd":"spot","at":[x,y]}))?;
                if spot["dialog"] == true
                    || !matches!(
                        spot["role"].as_str(),
                        None | Some(
                            "AXGroup"
                                | "AXWebArea"
                                | "AXImage"
                                | "AXCanvas"
                                | "AXScrollArea"
                                | "AXUnknown"
                        )
                    )
                {
                    return Err("I won't repeat clicks on an app control.".into());
                }
                let motion = self.host.native(json!({"cmd":"motion"}))?;
                if turn.major.is_none() || motion["major"].as_u64() != turn.major || cancelled() {
                    return Err("The surface changed before the click.".into());
                }
                self.host.native(json!({"cmd":"act","verb":"click","text":"","at":[x,y],"expected":home,"major":turn.major,"tracking":true}))?;
                Ok(())
            })();
            self.free(id);
            sent?;
            self.emit(
                id,
                "timing",
                json!({"tracked_click":n+1,"interval_ms":last.elapsed().as_millis()}),
            );
            last = Instant::now();
            loop {
                if cancelled() {
                    return Ok(End::Stopped);
                }
                if last.elapsed() > Duration::from_millis(500) {
                    return Err(format!("I couldn't verify click {}. I stopped.", n + 1));
                }
                let frame = self
                    .host
                    .native(json!({"cmd":"look","expected":home,"liveOnly":true,"ocr":false}))?;
                let Some(next) = frame["image"].as_str().and_then(Scene::decode) else {
                    thread::sleep(Duration::from_millis(2));
                    continue;
                };
                if !original.stable(&next) {
                    return Err("The workspace changed during tracking.".into());
                }
                let previous = turn.scene.as_ref().unwrap_or(&original);
                if !previous.changed(&next, x, y) {
                    thread::sleep(Duration::from_millis(3));
                    continue;
                }
                let next_marker = locate(&next)?;
                if n + 1 == count {
                    self.emit(
                        id,
                        "step",
                        format!("{count} clicks verified by target changes"),
                    );
                    return Ok(End::Done);
                }
                if let Some(found) = next_marker {
                    if found.contains(x, y) {
                        return Err("The marker did not move.".into());
                    }
                    marker = found;
                    turn.scene = Some(next);
                    turn.major = match frame["major"].as_u64() {
                        Some(major) => Some(major),
                        None => self.host.native(json!({"cmd":"motion"}))?["major"].as_u64(),
                    };
                    break;
                }
                thread::sleep(Duration::from_millis(3));
            }
        }
        Err("Tracking ended unexpectedly.".into())
    }
}

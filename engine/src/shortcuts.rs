//! Standalone accessibility tools. Only a parsed model step enters here.
use super::*;

impl Runtime {
    pub(super) fn access_tool(
        &self,
        id: u64,
        step: &Step,
        turn: &mut Turn,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<End> {
        let text = step.text.as_str();
        match step.verb {
            "badges" => {
                match text {
                    "on" => {
                        if self.moved(id) != turn.layout {
                            return Err("Window moved. Read again.".into());
                        }
                        self.host
                            .native(json!({"cmd":"numbers","controls":turn.controls}))?;
                    }
                    "off" => {
                        self.host.native(json!({"cmd":"hide_numbers"}))?;
                    }
                    _ => return Err("Invalid badge visibility.".into()),
                }
                Ok(End::Done)
            }
            "wheel" => {
                let lines = step.at[0];
                if lines.fract() != 0.
                    || lines == 0.
                    || lines.abs() > 30.
                    || !self.others(id).is_empty()
                {
                    return Err("Scroll needs a single active window and 1 to 30 lines.".into());
                }
                self.grab(id)?;
                let result = if cancelled() {
                    Ok(Value::Null)
                } else {
                    self.host
                        .native(json!({"cmd":"scroll_here","lines":lines as i32,"expected":turn.window}))
                };
                self.free(id);
                if result?["sent"] != true {
                    return Err("Scroll was not confirmed.".into());
                }
                Ok(End::Scrolled)
            }
            "badge" | "button" | "field" => {
                let target = if step.verb == "badge" {
                    let number = step.at[0];
                    if number.fract() != 0. || !(1.0..=65535.0).contains(&number) {
                        return Err("Invalid button number.".into());
                    }
                    self.host
                        .native(json!({"cmd":"number","number":number as u16}))?
                } else {
                    self.grab(id)?;
                    let scene = self.host.native(json!({"cmd":"read","exact":true}));
                    self.free(id);
                    let scene = scene?;
                    if scene["complete"] != true {
                        return Err("The control list is incomplete. Say show numbers to choose a visible control.".into());
                    }
                    if let Some((pid, window)) = turn.window {
                        if scene["pid"].as_i64() != Some(pid)
                            || scene["window"].as_u64() != Some(window)
                        {
                            return Err("The target window changed.".into());
                        }
                    }
                    let name = text.trim().to_lowercase();
                    let mut matches =
                        scene["controls"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|item| {
                                let role = if step.verb == "field" {
                                    item["field"] == true
                                } else {
                                    item["role"] == "AXButton"
                                };
                                role && item["label"]
                                    .as_str()
                                    .is_some_and(|label| label.trim().to_lowercase() == name)
                            });
                    let item = matches
                        .next()
                        .ok_or("No exact control match. Say show numbers.")?;
                    if matches.next().is_some() {
                        return Err("Several controls match. Say show numbers.".into());
                    }
                    item.clone()
                };
                let key = target["key"].as_str().ok_or("Show numbers again first.")?;
                if let Some(what) = caution::click(&target) {
                    let agreed = turn
                        .agreed
                        .take()
                        .is_some_and(|q| caution::covers(&q, &what));
                    if !agreed && !self.permit(id, &format!("Should I {what}?"), cancelled) {
                        return Ok(End::Stopped);
                    }
                }
                if cancelled() {
                    return Ok(End::Stopped);
                }
                if self.moved(id) != turn.layout {
                    return Err("Window moved. Read again.".into());
                }
                self.host.native(json!({"cmd":"press","key":key}))?;
                Ok(if target["field"] == true {
                    End::Done
                } else {
                    End::Dispatched
                })
            }
            _ => Err("Unknown accessibility tool.".into()),
        }
    }
}

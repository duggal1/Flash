//! An exact label can avoid a planner round trip. A partial tree, duplicate,
//! stale ticket, unsupported role, or uncertain result must not become success.
use super::*;
fn normalize(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
fn resolve(scene: &Scene, kind: &str, name: &str) -> Result<Action> {
    let wanted = normalize(name);
    if wanted.is_empty() || scene.ticket.is_empty() || !(1..=96).contains(&scene.targets.len()) {
        return Err("Missing label or expired scene.".into());
    }
    let mut found = scene
        .targets
        .iter()
        .filter(|t| normalize(&t.label) == wanted);
    let t = found
        .next()
        .ok_or("No exact label. Say show numbers to choose a control.")?;
    if found.next().is_some()
        || t.id == 0
        || scene
            .targets
            .iter()
            .filter(|other| other.id == t.id)
            .count()
            != 1
    {
        return Err("Several controls match. Say show numbers to choose one.".into());
    }
    let id = t.id;
    match (kind, t.role.as_str()) {
        ("point_label", _) => Ok(Action::Point { id }),
        (
            "activate_label",
            "AXButton" | "AXLink" | "AXCheckBox" | "AXRadioButton" | "AXMenuButton"
            | "AXPopUpButton",
        ) => Ok(Action::Press { id }),
        ("focus_label", "AXTextField" | "AXTextArea" | "AXComboBox") => Ok(Action::Focus { id }),
        _ => Err("This control does not support that operation.".into()),
    }
}

impl Runtime {
    pub(super) fn labeled(
        &self,
        id: u64,
        flag: &AtomicBool,
        kind: &str,
        name: &str,
    ) -> Result<String> {
        let data = {
            let _input = self.lease.lock().unwrap();
            if flag.load(Ordering::Acquire) {
                return Err("Stopped".into());
            }
            self.host.native(json!({"cmd":"scene","app":""}))?
        };
        if data["complete"] != true {
            return Err("Only part of this window was readable. Say show numbers.".into());
        }
        let scene: Scene = serde_json::from_value(data).map_err(|e| e.to_string())?;
        let action = resolve(&scene, kind, name)?;
        let preview = action.preview(Mode::Control, &scene)?;
        let press = matches!(action, Action::Press { .. });
        let permit = Permit::new(action, scene);
        if press && !self.review(id, &preview, flag) {
            return Ok("Cancelled".into());
        }
        let _input = self.lease.lock().unwrap();
        let r = permit.commit(flag, |op, ticket| {
            self.host
                .native(json!({"cmd":"apply","action":op,"ticket":ticket}))
        })?;
        let note = r["note"].as_str().ok_or("No action receipt.")?;
        if r["verified"] != true {
            return Err(format!("Unconfirmed · {note}"));
        }
        Ok(note.to_owned())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unique_in_every_position_and_never_guess_across_roles() {
        for n in 1..=96u32 {
            let mut scene = Scene {
                ticket: "ticket".into(),
                targets: (1..=n)
                    .map(|id| Target {
                        id,
                        label: format!("Option {id}"),
                        role: "AXButton".into(),
                    })
                    .collect(),
                ..Scene::default()
            };
            scene
                .targets
                .rotate_left((n as usize * 7 / 13) % n as usize);
            for id in 1..=n {
                let name = format!("  oPTion  {id} ");
                assert_eq!(
                    resolve(&scene, "activate_label", &name),
                    Ok(Action::Press { id })
                );
                scene.targets.push(Target {
                    id: n + 1,
                    role: "AXLink".into(),
                    label: name.clone(),
                });
                assert!(resolve(&scene, "activate_label", &name).is_err());
                scene.targets.pop();
            }
            assert!(resolve(&scene, "activate_label", "Option").is_err());
            scene.ticket.clear();
            assert!(resolve(&scene, "activate_label", "Option 1").is_err());
        }
    }
}

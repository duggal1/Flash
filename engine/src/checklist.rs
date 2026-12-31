//! One planner-owned list stays with a task as it changes windows or sessions.
use super::*;

#[derive(Default)]
pub(in crate::runtime) struct Checklist {
    goal: String,
    items: Vec<(String, Option<String>)>,
}

impl Checklist {
    pub(super) fn new(goal: String) -> Self {
        Self {
            goal,
            items: Vec::new(),
        }
    }

    pub(super) fn empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(super) fn pending(&self) -> bool {
        self.items.iter().any(|(_, result)| result.is_none())
    }

    pub(super) fn summary(&self) -> String {
        let mut text = String::new();
        for (i, (item, result)) in self.items.iter().enumerate() {
            text.push_str(&format!(
                "\n{} {} — {}",
                i + 1,
                item,
                result.as_deref().unwrap_or("PENDING")
            ));
        }
        text
    }

    pub(super) fn add(&mut self, item: &str) {
        if !self.items.iter().any(|(old, _)| old == item) {
            self.items.push((item.to_owned(), None));
        }
    }

    fn verify(&mut self, n: f64, observation: &str) -> Result<()> {
        if n < 1. || n.fract() != 0. || n > self.items.len() as f64 {
            return Err("Unknown checklist item. Use a listed number.".into());
        }
        self.items[n as usize - 1]
            .1
            .get_or_insert_with(|| observation.to_owned());
        Ok(())
    }
}

impl Runtime {
    pub(super) fn checklist_step(&self, id: u64, step: &Step, turn: &mut Turn) -> Result<()> {
        let mut live = self.live.lock().unwrap();
        let me = live.iter_mut().find(|t| t.id == id).ok_or("Task ended")?;
        match step.verb {
            "item" => {
                if turn.split || !me.children.is_empty() {
                    return Err("Already delegated. Do not duplicate work.".into());
                }
                me.list.add(&step.text);
            }
            "verified" => {
                if turn.acted || turn.presses > 0 || !turn.later || turn.blocked || turn.items_added
                {
                    return Err(
                        "Inspect the outcome on a fresh screen before recording evidence.".into(),
                    );
                }
                me.list.verify(step.at[0], &step.text)?;
            }
            "steer" => {
                if turn.later
                    || turn.acted
                    || me.parent.is_some()
                    || !me.list.items.is_empty()
                    || !me.children.is_empty()
                {
                    return Err("Resume only as the first step of a follow-up.".into());
                }
                let mut saved = self.unfinished.lock().unwrap();
                let pos = saved
                    .iter()
                    .position(|(key, _)| *key as f64 == step.at[0])
                    .ok_or("Already resumed or no longer available. Inspect current work first.")?;
                let (_, list) = saved.remove(pos).unwrap();
                me.title = format!("{} — {}", list.goal, me.title);
                me.list = list;
                turn.ran.push(format!("They added: {}", step.text));
                turn.look = true;
            }
            _ => unreachable!(),
        }
        turn.items_added |= step.verb == "item";
        turn.pending = me.list.pending();
        me.worked = true;
        if let Some(last) = self
            .last_said
            .lock()
            .unwrap()
            .as_mut()
            .filter(|l| me.asked(&l.words))
        {
            last.worked = true;
        }
        let total = me.list.items.len();
        let completed = me
            .list
            .items
            .iter()
            .filter(|(_, proof)| proof.is_some())
            .count();
        drop(live);
        if step.verb == "verified" {
            self.emit(id, "status", format!("{completed} of {total} done"));
        }
        turn.idle = false;
        Ok(())
    }

    pub(super) fn checklist_context(&self, id: u64, message: &mut String, first: bool) -> bool {
        let live = self.live.lock().unwrap();
        let Some(me) = live.iter().find(|t| t.id == id) else {
            return false;
        };
        if !me.list.items.is_empty() {
            message.push_str(&format!("\nOriginal goal: {}\nChecklist. Only do pending work. Inspect uncertain effects before retrying. Record verified N EVIDENCE for each observed result.{}",
                me.list.goal, me.list.summary()));
        } else if first && me.parent.is_none() {
            for (key, list) in self.unfinished.lock().unwrap().iter().rev() {
                message.push_str(&format!("\nUnfinished {key}: {}{}\nIf continuing this request write only steer {key} TEXT with their full new instructions.", list.goal, list.summary()));
            }
        }
        me.list.pending()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_progress_preserves_first_observation() {
        let mut list = Checklist::new("batch".into());
        for item in ["first", "second", "first"] {
            list.add(item);
        }
        for n in [0., -1., 1.5, 3.] {
            assert!(list.verify(n, "invalid").is_err());
        }
        list.verify(1., "seen").unwrap();
        list.verify(1., "changed").unwrap();
        assert!(list.pending());
        assert_eq!(list.summary(), "\n1 first — seen\n2 second — PENDING");
        list.verify(2., "visible").unwrap();
        assert!(!list.pending());
    }
}

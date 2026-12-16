//! Portable parts of Flash. Desktop authority lives behind a separate bridge.
pub mod assets;
pub mod commands;
pub mod planner;
pub mod proposals;
pub mod speech;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: u32,
    pub role: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Scene {
    pub app: String,
    pub window: String,
    pub targets: Vec<Target>,
    // Private unpredictable ticket. Never shipped in planner prompts.
    #[serde(skip_serializing, default)]
    pub ticket: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Batch { tasks: Vec<commands::Goal> },
    Focus { id: u32 },
    Point { id: u32 },
    Press { id: u32 },
    Insert { id: u32, text: String },
    Scroll { id: u32, amount: i32 },
    Open { app: String },
    Tile { side: Side },
    Wait,
    Finish,
    Ask { question: String },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Route,
    Chat,
    Guide,
    Control,
    Code,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    #[serde(default)]
    pub context: Vec<String>,
    pub goal: String,
    pub mode: Mode,
    pub model: String,
    pub personality: String,
    pub agents: u8,
    pub speak: bool,
}
impl Request {
    pub fn validate(&self) -> Result<()> {
        if self.context.len() > 8
            || self.context.iter().map(String::len).sum::<usize>() > 80000
            || !matches!(self.mode, Mode::Chat | Mode::Route) && !self.context.is_empty()
        {
            return Err("Prior answers are available only for speech routing and chat.".into());
        }
        if self.goal.trim().is_empty() || self.goal.len() > 12000 || self.personality.len() > 900 {
            return Err("Enter a shorter request.".into());
        }
        if self.model.is_empty()
            || self.model.len() > 100
            || self.model.starts_with('-')
            || !self
                .model
                .bytes()
                .all(|x| x.is_ascii_alphanumeric() || b"-_.".contains(&x))
        {
            return Err("Check the Claude model ID.".into());
        }
        if !(1..=8).contains(&self.agents) || self.agents != 1 && self.mode != Mode::Code {
            return Err("Choose one to eight code agents.".into());
        }
        Ok(())
    }
}
impl Action {
    pub fn preview(&self, mode: Mode, scene: &Scene) -> Result<String> {
        use Action::*;
        if matches!(self, Finish | Wait) {
            return Ok(String::new());
        }
        if let Ask { question } = self {
            return Ok(question.to_string());
        }
        if mode != Mode::Control && !(mode == Mode::Guide && matches!(self, Point { .. })) {
            return Err("This mode cannot change your desktop.".into());
        }
        if let Open { app } = self {
            if app.trim().is_empty()
                || app.len() > 80
                || app.chars().any(|x| x.is_control() || "/:\\".contains(x))
            {
                return Err("Invalid application name".into());
            }
            return Ok(format!("Open {app}"));
        }
        if scene.ticket.is_empty() {
            return Err("Select a window with Accessibility enabled.".into());
        }
        let label = |id: &u32| -> Result<String> {
            let mut found = scene.targets.iter().filter(|t| t.id == *id);
            let t = found.next().ok_or("Expired target")?;
            if scene.targets.iter().any(|other| {
                other.id != *id
                    && other.role == t.role
                    && other.label.trim().to_lowercase() == t.label.trim().to_lowercase()
            }) {
                return Err(
                    "Several controls share this label. Narrow the window and try again.".into(),
                );
            }
            if found.next().is_some() {
                return Err("Ambiguous target".into());
            }
            Ok(format!(
                "{} · {} · {} #{} {}",
                scene.app, scene.window, t.role, id, t.label
            ))
        };
        match self {
            Press { id } => Ok(format!("Press {}", label(id)?)),
            Focus { id } => Ok(format!("Focus {}", label(id)?)),
            Point { id } => Ok(format!("Show {}", label(id)?)),
            Insert { id, text }
                if !text.is_empty() && text.len() <= 8000 && !text.contains('\0') =>
            {
                Ok(format!("Insert in {}\n{}", label(id)?, text))
            }
            Scroll { id, amount } if (1..=10).contains(&amount.unsigned_abs()) => Ok(format!(
                "Scroll {} by {} steps in {}",
                if *amount < 0 { "down" } else { "up" },
                amount.unsigned_abs(),
                label(id)?
            )),
            Tile { side } => Ok(format!(
                "Resize {} · {} to {side:?}",
                scene.app, scene.window
            )),
            _ => Err("Invalid operation or bounds.".into()),
        }
    }
}
// A permit is single use. No component can invoke the same approved operation twice.
pub struct Permit {
    pub action: Action,
    pub scene: Scene,
    issued: std::time::Instant,
}
impl Permit {
    pub fn new(action: Action, scene: Scene) -> Self {
        Self {
            action,
            scene,
            issued: std::time::Instant::now(),
        }
    }
    pub fn commit<T>(
        self,
        stop: &AtomicBool,
        apply: impl FnOnce(&Action, &str) -> Result<T>,
    ) -> Result<T> {
        if stop.load(Ordering::Acquire) || self.issued.elapsed().as_secs() >= 45 {
            return Err("Stopped or expired".into());
        }
        apply(&self.action, &self.scene.ticket)
    }
}
#[derive(Default)]
pub struct Jobs {
    live: Mutex<std::collections::HashMap<u64, Arc<AtomicBool>>>,
}
impl Jobs {
    pub fn reserve(&self, ids: &[u64]) -> Result<Vec<Arc<AtomicBool>>> {
        let mut live = self.live.lock().unwrap();
        if ids.is_empty()
            || live.len() + ids.len() > 16
            || ids.iter().collect::<HashSet<_>>().len() != ids.len()
            || ids.iter().any(|i| live.contains_key(i))
        {
            return Err("Sixteen workers maximum. Stop a task first.".into());
        }
        Ok(ids
            .iter()
            .map(|id| {
                let flag = Arc::new(AtomicBool::new(false));
                live.insert(*id, flag.clone());
                flag
            })
            .collect())
    }
    pub fn stop(&self, id: Option<u64>) {
        for (k, v) in self.live.lock().unwrap().iter() {
            if id.is_none() || id == Some(*k) {
                v.store(true, Ordering::Release)
            }
        }
    }
    pub fn finish(&self, id: u64) {
        self.live.lock().unwrap().remove(&id);
    }
}
#[cfg(feature = "native")]
pub mod runtime;
#[cfg(feature = "native")]
pub mod voice;

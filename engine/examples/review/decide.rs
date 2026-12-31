//! Replay synthetic planner inputs without instantiating a host or executing actions.
use super::report;
use flash_engine::{brain::Brain, Result};
use serde_json::{json, Value};
use std::{
    io::{self, BufRead},
    sync::Arc,
    time::Instant,
};

pub fn compare(model: &str) -> Result<()> {
    let brain = Arc::new(Brain::for_reviews());
    brain.configure(model, "")?;
    let start = Instant::now();
    brain.warm()?;
    report(json!({"ready":brain.model(),"startup_ms":start.elapsed().as_millis()}));
    for line in io::stdin().lock().lines() {
        let value: Value =
            serde_json::from_str(&line.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if !value["request"].is_string() || !value["available"].is_array() {
            return Err("Provide a frozen review observation.".into());
        }
        let begin = Instant::now();
        let mut mind = brain.mind();
        let mut text = String::new();
        let mut first = None;
        let result = brain.ask(&mut mind, &value.to_string(), None, &|| false, &mut |s| {
            first.get_or_insert(begin.elapsed().as_millis());
            text.push_str(s)
        });
        let record = json!({"first":first,"elapsed":begin.elapsed().as_millis(),"metrics":mind.metrics(),
            "error":result.as_ref().err(),"decision":serde_json::from_str::<Value>(&text).ok()});
        report(record);
        if result.is_err() {
            break;
        }
        brain.release(mind);
    }
    Ok(())
}

//! The only words that never reach the model. Stop ends the voice and the work together, at once,
//! even with no network. Everything else a person says is the model's to understand.

/// The whole utterance, never the start of a longer request.
pub fn stop(text: &str) -> bool {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    match words[..] {
        ["stop", "talking"] | ["stop", "the", "voice"] => true,
        // "Stop, stop, stop" is one word said urgently.
        _ => !words.is_empty() && words.iter().all(|w| *w == "stop"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_stop_is_handled_here() {
        for said in ["Stop.", "stop stop stop", "Stop talking.", "Stop the voice."] { assert!(super::stop(said), "{said}"); }
        for said in ["stop speaking", "stop the music", "stop i want you to open up chrome", "mute the microphone", "yes", "never mind", "open Chrome", ""] { assert!(!super::stop(said), "{said}"); }
    }
}

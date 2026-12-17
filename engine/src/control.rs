//! The only words that never reach the model: stop, the microphone, and the answer to a question
//! Flash is waiting on. They must work at once, even with no network. Everything else is the model's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Stop,
    Hush,
    Mute,
    Pause,
    Resume,
    Yes,
    No,
    EndDictation,
}

/// Matches a whole utterance, never the start of a longer request.
pub fn word(text: &str) -> Option<Word> {
    let lower = text.to_lowercase().replace('’', "'");
    let mut words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .collect();
    while matches!(words.first(), Some(&("flash" | "hey" | "okay" | "ok"))) && words.len() > 1 {
        words.remove(0);
    }
    while matches!(words.last(), Some(&("flash" | "please" | "now"))) && words.len() > 1 {
        words.pop();
    }
    words.retain(|w| *w != "the");
    // "Stop, stop, stop" is one word said urgently.
    if words.len() > 1 && words.iter().all(|w| *w == words[0]) {
        words.truncate(1);
    }
    use Word::*;
    Some(match words.join(" ").as_str() {
        "stop" | "stop it" | "stop that" | "stop everything" | "stop all" | "cancel"
        | "cancel that" | "cancel it" | "abort" | "never mind" | "nevermind" => Stop,
        "stop talking" | "be quiet" | "quiet" | "shut up" | "hush" => Hush,
        "mute microphone" | "mute mic" | "mute my microphone" | "turn off microphone"
        | "turn microphone off" | "microphone off" => Mute,
        "pause commands" | "pause listening" | "stop listening" | "go to sleep" => Pause,
        "resume commands" | "resume listening" | "start listening" | "wake up" => Resume,
        "yes" | "yeah" | "yep" | "yes do it" | "yes go ahead" | "approve" | "do it"
        | "go ahead" | "go for it" | "confirm" | "sure" | "ok" | "okay" | "send it" | "yes send it"
        | "correct" => Yes,
        "no" | "nope" | "no don't" | "don't" | "do not" | "don't do it" | "reject" => No,
        "stop dictation" | "end dictation" | "finish dictation" | "dictation off" => EndDictation,
        _ => return None,
    })
}

/// Spoken credentials never reach a transcript, a card or the model.
pub fn secret(text: &str) -> bool {
    let plain = text.to_ascii_lowercase().replace([':', '=', ',', '-'], " ");
    let words = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    [
        "password is ",
        "passphrase is ",
        "passcode is ",
        "my pin is ",
        "one time code is ",
        "verification code is ",
        "api key is ",
        "recovery code is ",
        "secret key is ",
    ]
    .iter()
    .any(|marker| words.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_whole_control_phrases_are_local() {
        for (said, want) in [
            ("Stop.", Word::Stop),
            ("stop stop stop", Word::Stop),
            ("Hey Flash, stop it now", Word::Stop),
            ("Never mind.", Word::Stop),
            ("Mute the microphone", Word::Mute),
            ("stop listening", Word::Pause),
            ("Wake up, Flash.", Word::Resume),
            ("Yes, please.", Word::Yes),
            ("Okay", Word::Yes),
            ("Don’t!", Word::No),
            ("finish dictation", Word::EndDictation),
        ] {
            assert_eq!(word(said), Some(want), "{said}");
        }
    }
    #[test]
    fn every_other_request_goes_to_the_model() {
        for said in [
            "stop i want you to open up chrome",
            "open Chrome",
            "lower the volume",
            "mute the video",
            "mute",
            "cancel my flight",
            "stop the music",
            "yes but change the subject first",
            "scroll down",
            "what time is it",
            "reduce background noise",
            "click number five",
            "",
        ] {
            assert_eq!(word(said), None, "{said}");
        }
    }
    #[test]
    fn spoken_credentials_are_caught() {
        assert!(secret("my password is hunter two"));
        assert!(secret("The verification code is: 123 456"));
        assert!(!secret("open the password settings"));
        assert!(!secret("reset my password please"));
    }
}

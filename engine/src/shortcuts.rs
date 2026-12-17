// Exact destinations only. Extra clauses stay with the planner.
pub(super) fn destination(words: &str) -> Option<&'static str> {
    let lower = words
        .trim()
        .trim_end_matches(['.', '!'])
        .to_ascii_lowercase();
    let request = lower.strip_prefix("please ").unwrap_or(&lower);
    let name = ["open up ", "open ", "launch ", "go to "]
        .iter()
        .find_map(|prefix| request.strip_prefix(prefix))?;
    match name {
        "safari" => Some("Safari"),
        "chrome" | "google chrome" => Some("Google Chrome"),
        "finder" => Some("Finder"),
        "notes" => Some("Notes"),
        "calculator" => Some("Calculator"),
        "calendar" => Some("Calendar"),
        "mail" => Some("Mail"),
        "messages" => Some("Messages"),
        "music" => Some("Music"),
        "preview" => Some("Preview"),
        "system settings" => Some("System Settings"),
        "gmail" | "gmail inbox" | "gmail in chrome" => Some("https://mail.google.com/mail/"),
        "gmail compose" | "a new gmail draft" => Some("https://mail.google.com/mail/?view=cm&fs=1"),
        "google calendar" => Some("https://calendar.google.com/calendar/"),
        "google calendar event editor" => {
            Some("https://calendar.google.com/calendar/render?action=TEMPLATE")
        }
        "google drive" => Some("https://drive.google.com/"),
        "google docs" => Some("https://docs.google.com/document/"),
        "google sheets" => Some("https://docs.google.com/spreadsheets/"),
        "google slides" => Some("https://docs.google.com/presentation/"),
        "google maps" => Some("https://maps.google.com/"),
        "youtube" => Some("https://www.youtube.com/"),
        "lichess" => Some("https://lichess.org/"),
        "chess.com" => Some("https://www.chess.com/"),
        _ => None,
    }
}

pub(super) fn badge(words: &str) -> Option<u16> {
    let small = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    let tens = [
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    let value = if words.bytes().all(|b| b.is_ascii_digit()) {
        words.parse().ok()?
    } else if let Some(n) = small.iter().position(|w| *w == words) {
        n as u16
    } else {
        let (ten, unit) = words
            .split_once([' ', '-'])
            .map_or((words, None), |(t, u)| (t, Some(u)));
        let base = 20 + 10 * tens.iter().position(|w| *w == ten)? as u16;
        match unit {
            Some(u) => base + 1 + small[1..10].iter().position(|w| *w == u)? as u16,
            None => base,
        }
    };
    (value > 0).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_destinations_launch() {
        assert_eq!(
            destination("Please open up Gmail!"),
            Some("https://mail.google.com/mail/")
        );
        assert_eq!(
            destination("open google calendar"),
            Some("https://calendar.google.com/calendar/")
        );
        assert_eq!(destination("open calendar"), Some("Calendar"));
        for phrase in [
            "open gmail?",
            "open gmail and reply",
            "open gmail.com.example",
            "open gmail then send",
            "don't open gmail",
        ] {
            assert_eq!(destination(phrase), None);
        }
    }

    #[test]
    fn spoken_badges_are_exact() {
        for (spoken, value) in [
            ("seven", 7),
            ("twenty one", 21),
            ("sixty-six", 66),
            ("99", 99),
        ] {
            assert_eq!(badge(spoken), Some(value));
        }
        for malformed in [
            "",
            "0",
            "zero",
            "one three",
            "seven and send",
            "21!",
            "sixty ten",
            "65536",
        ] {
            assert_eq!(badge(malformed), None);
        }
    }
}

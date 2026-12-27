//! The model's side of the conversation: one command per line, each run as soon as it is complete.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub verb: &'static str,
    pub at: Vec<f64>,
    pub text: String,
}

/// Verb, how many numbers may lead, and whether text follows.
const VERBS: &[(&str, usize, usize, bool)] = &[
    ("guide", 0, 0, false),
    ("private", 0, 0, false),
    ("badges", 0, 0, true),
    ("badge", 1, 1, false),
    ("button", 0, 0, true),
    ("field", 0, 0, true),
    ("wheel", 1, 1, false),
    ("press", 0, 0, true),
    ("gather", 1, 1, true),
    ("open", 0, 0, true),
    ("add", 0, 0, true),
    ("close", 0, 0, true),
    ("tap", 0, 0, true),
    ("grid", 4, 4, true),
    ("python", 0, 0, true),
    ("chess", 0, 0, true),
    ("sudoku", 0, 0, true),
    ("quit", 0, 0, true),
    ("click", 2, 2, false),
    ("track", 3, 3, false),
    ("double", 2, 2, false),
    ("right", 2, 2, false),
    ("move", 2, 2, false),
    ("drag", 4, 4, false),
    ("draw", 4, 400, false),
    ("scroll", 3, 4, false),
    ("type", 0, 0, true),
    ("key", 0, 0, true),
    ("hold", 0, 0, true),
    ("window", 4, 4, true),
    ("arrange", 0, 0, true),
    ("appearance", 0, 0, true),
    ("point", 2, 2, true),
    ("fill", 0, 0, true),
    ("menu", 0, 0, true),
    ("stuck", 0, 0, true),
    ("split", 0, 0, true),
    ("tabs", 0, 0, false),
    ("shot", 0, 0, true),
    ("film", 0, 0, true),
    ("attach", 0, 0, true),
    ("sound", 0, 0, true),
    ("tab", 0, 0, true),
    ("pane", 0, 0, true),
    ("run", 0, 0, true),
    ("change", 0, 0, true),
    ("say", 0, 0, true),
    ("talk", 0, 0, true),
    ("confirm", 0, 0, true),
    ("handoff", 0, 0, true),
    ("wait", 1, 1, false),
    ("look", 0, 0, false),
    ("done", 0, 0, false),
    ("ignore", 0, 0, false),
    ("task", 0, 0, true),
    ("steer", 1, 1, true),
    ("stop", 1, 1, false),
    ("answer", 0, 0, true),
    ("later", 0, 0, true),
    ("code", 0, 1, true),
    ("flash", 0, 0, true),
    ("hear", 0, 1, false),
    ("captions", 0, 0, true),
    ("agents", 0, 0, true),
    ("remember", 0, 0, true),
    ("forget", 0, 0, true),
    ("recall", 0, 0, true),
];

impl Step {
    /// `None` is prose. An error names a command that cannot run as written.
    pub fn parse(line: &str) -> Option<Result<Step, String>> {
        // A stray colon, dash or number in front never throws a command away: one did, and a comment was never posted.
        let line = line.trim().trim_start_matches(|c: char| matches!(c, ':' | '-' | '*' | '>' | '`' | ' '));
        let line = line.split_once(". ").filter(|(n, _)| !n.is_empty() && n.len() < 3 && n.bytes().all(|b| b.is_ascii_digit())).map_or(line, |(_, rest)| rest).trim();
        let (word, mut rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        // Commands are small letters. "Quit this step." is a sentence, and once it closed an app.
        let capital = word.starts_with(|c: char| c.is_ascii_uppercase()) && !word.ends_with(':');
        let word = word.trim_end_matches(':').to_ascii_lowercase();
        // A line copied from the screen list, like button "Save" 700 134, means that control.
        if matches!(word.as_str(), "button" | "field" | "press" | "link" | "checkbox" | "menu" | "tab" | "option" | "toggle" | "row" | "item" | "cell") && rest.trim().starts_with('"') {
            let mut parts = rest.trim().rsplitn(3, ' ');
            if let (Some(Ok(y)), Some(Ok(x)), Some(name)) = (parts.next().map(str::parse::<u32>), parts.next().map(str::parse::<u32>), parts.next()) {
                if name.trim_end().ends_with('"') && name.len() > 2 {
                    return Some(Ok(Step { verb: "click", at: vec![x as f64, y as f64], text: String::new() }));
                }
            }
        }
        // "cmd+r" alone on a line is that key. It was skipped, and a broken page was never reloaded.
        if rest.is_empty() && ["cmd+", "ctrl+", "option+", "shift+"].iter().any(|k| word.starts_with(k)) {
            return Some(Ok(Step { verb: "key", at: vec![], text: word }));
        }
        let &(verb, least, most, wants_text) = VERBS.iter().find(|v| v.0 == word)?;
        if capital && wants_text && least == 0 && !rest.trim().is_empty() { return None; }
        rest = rest.trim();
        let mut at = Vec::new();
        while at.len() < most {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == ',')
                .unwrap_or(rest.len());
            let Ok(n) = rest[..end].parse::<f64>() else { break };
            // A task that does not exist is answered where tasks are known.
            if !n.is_finite() || n.abs() > 100_000. && !matches!(verb, "stop" | "steer") {
                return Some(Err(format!("{line}: number out of range")));
            }
            at.push(n);
            rest = rest[end..].trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        }
        // "look at the page" and "done with that" are sentences, not commands.
        if at.len() < least && most > 0 || !wants_text && !rest.is_empty() {
            return if most == 0 { None } else { Some(Err(format!("{line}: wrong numbers"))) };
        }
        if wants_text && rest.is_empty() && !matches!(verb, "point" | "gather" | "agents" | "shot" | "attach" | "chess" | "sudoku") {
            return Some(Err(format!("{line}: nothing to {verb}")));
        }
        if verb == "code" && at.is_empty() { at.push(1.); }
        if verb == "draw" && at.len() % 2 != 0 {
            at.pop();
        }
        let text = match verb {
            "type" | "python" => unescape(rest),
            // press "Save" and press Save are the same.
            "press" | "button" | "field" if rest.len() > 2 && rest.starts_with('"') && rest.ends_with('"') => rest[1..rest.len() - 1].to_owned(),
            // The shell's way to write the same command. It looked for an app called "-a Safari".
            "open" if rest.starts_with("-a ") => rest[3..].trim().trim_matches(['"', '\'']).to_owned(),
            _ => rest.to_owned(),
        };
        Some(Ok(Step { verb, at, text }))
    }
    /// Steps whose effect shows only in the next picture.
    pub fn unseen(&self) -> bool {
        matches!(
            self.verb,
            "click" | "double" | "right" | "drag" | "draw" | "type" | "key" | "hold" | "handoff" | "tap" | "grid" | "sudoku"
        )
    }
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some('n')) => {
                chars.next();
                out.push('\n')
            }
            ('\\', Some('t')) => {
                chars.next();
                out.push('\t')
            }
            ('\\', Some('\\')) => {
                chars.next();
                out.push('\\')
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ok(line: &str) -> Step {
        Step::parse(line).unwrap().unwrap()
    }
    #[test]
    fn a_stray_mark_loses_nothing() {
        assert_eq!(ok(": click 843 507").at, [843., 507.]);
        assert_eq!((ok("- press Send").text.as_str(), ok("2. open Notes").text.as_str()), ("Send", "Notes"));
        assert_eq!(ok("fill Add a comment | Love it! | Comment").verb, "fill");
        assert!(Step::parse("text me tomorrow").is_none() && Step::parse(": The menu is open.").is_none());
    }

    #[test]
    fn commands_parse_with_numbers_and_text() {
        assert_eq!(ok("open Google Chrome").text, "Google Chrome");
        assert_eq!((ok("open -a Safari").text.as_str(), ok("open -a \"Google Chrome\"").text.as_str()), ("Safari", "Google Chrome"));
        assert_eq!(ok("click 820 103").at, [820., 103.]);
        assert_eq!(ok("Click: 820, 103").at, [820., 103.]);
        assert_eq!(ok("scroll 500 400 -10").at, [500., 400., -10.]);
        assert_eq!(ok("scroll 500 400 -3 30").at.len(), 4);
        let place = ok("window 0 25 720 875 Google Chrome");
        assert_eq!(ok("arrange right").text, "right");
        assert_eq!((place.at.len(), place.text.as_str()), (4, "Google Chrome"));
        assert_eq!(ok("type 42 is the answer\\nnext").text, "42 is the answer\nnext");
        assert_eq!(ok("draw 1 2 3 4 5 6 7").at.len(), 6);
        assert_eq!(ok("key cmd+shift+t").text, "cmd+shift+t");
        assert_eq!(ok("done").verb, "done");
        assert_eq!(ok("code 3 redesign the page").at, [3.]);
        assert_eq!((ok("code review the page").at[0], ok("code review the page").text.as_str()), (1., "review the page"));
        assert_eq!(ok("stop 1797617902").at, [1797617902.]);
        let steer = ok("steer 4 the second video instead");
        assert_eq!((steer.at[0], steer.text.as_str()), (4., "the second video instead"));
        assert_eq!(ok("stop 2").at, [2.]);
        assert_eq!((ok("agents").verb, ok("agents Flash").text.as_str()), ("agents", "Flash"));
        assert_eq!((ok("shot").verb, ok("shot 10 20 300 200").text.as_str(), ok("attach").verb), ("shot", "10 20 300 200", "attach"));
        let copied = ok("button \"Freeze 2 rows\" 700 134");
        assert_eq!((copied.verb, copied.at), ("click", vec![700., 134.]));
        assert_eq!((ok("press \"Save\"").verb, ok("press \"Save\"").text.as_str()), ("press", "Save"));
        assert_eq!(ok("button Row 2 3").verb, "button");
        let gather = ok("gather 6 pictures");
        assert_eq!((gather.at[0], gather.text.as_str(), ok("gather 4").at[0]), (6., "pictures", 4.));
        let grid = ok("grid 100 200 500 600 53..7..../6..195...");
        assert_eq!((grid.at.len(), grid.text.as_str()), (4, "53..7..../6..195..."));
        assert_eq!(ok("python for i in range(3):\\n print(i)").text, "for i in range(3):\n print(i)");
        assert_eq!(ok("press Bookmark near Storm at sea").text, "Bookmark near Storm at sea");
        assert_eq!(ok("run osascript -e \"set volume output volume 30\"").verb, "run");
    }
    #[test]
    fn broken_commands_never_run_half_read() {
        for line in ["click 820", "click the button", "drag 1 2 3", "open", "type ", "click 1 2 3", "click nan 4"] {
            assert!(Step::parse(line).unwrap().is_err(), "{line}");
        }
    }
    #[test]
    fn prose_is_not_a_command() {
        for line in ["The capital is Tokyo.", "done with that", "look at the page", "", "```", "Quit this step.", "Task 13 is already handling that.", "Open the page first, then read it.", "(the inbox is read)"] {
            assert!(Step::parse(line).is_none(), "{line}");
        }
    }
}

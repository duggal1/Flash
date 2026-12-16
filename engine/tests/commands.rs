use flash_engine::{commands::*, proposals::materialize, Mode, Request};
use Command::*;
#[test]
fn spoken_controls() {
    for (text, want) in [
        ("Hey Flash, stop!", Stop(None)),
        ("stop task thirty-two", Stop(Some(32))),
        ("Mute microphone.", Mute),
        ("press number five", Local("press".into(), "5".into())),
        ("Flash, approve four six", Review(true, 46)),
        ("reject 72", Review(false, 72)),
        ("read task fifteen", Repeat(Some(15))),
        ("open settings", Settings(true)),
        (
            "open Chrome",
            Local("launch".into(), "Google Chrome".into()),
        ),
        ("jump", Local("key".into(), "space".into())),
        (
            "terminal draft git status",
            Local("terminal".into(), "git status".into()),
        ),
        (
            "search YouTube for Buzz Knowledge",
            Local("youtube".into(), "Buzz Knowledge".into()),
        ),
        (
            "tell task five explain this",
            Local("follow".into(), "5 explain this".into()),
        ),
        ("approve abc", Ignore),
        ("pause commands", Pause),
    ] {
        assert_eq!(parse(text, false, false), want, "{text}")
    }
}
#[test]
fn literal_and_paused() {
    assert_eq!(
        parse("Approve seven", true, false),
        Text("Approve seven".into())
    );
    assert_eq!(parse("new paragraph", true, false), Text("\n\n".into()));
    assert_eq!(parse("stop", true, false), Stop(None));
    assert_eq!(parse("open Chrome", false, true), Ignore);
    assert_eq!(parse("resume listening", false, true), Wake);
    assert_eq!(
        parse("type hello new task close mail", false, false),
        Text("hello new task close mail".into())
    );
    assert_eq!(parse("stop sign", false, false), Free("stop sign".into()));
    assert_eq!(parse("approve 44 and press send", false, false), Ignore);
}
#[test]
fn fan_out() {
    let s="spawn five Claude Code agents to rebuild Mars new task open YouTube new task open gmail new task open X new task open Terminal";
    let parts = split(s);
    assert_eq!(parts.len(), 5);
    assert!(matches!(
        parse(parts[0], false, false),
        Task(Mode::Code, _, 5)
    ));
    for part in &parts[1..] {
        assert!(matches!(parse(part, false, false), Local(..)))
    }
    assert!(matches!(parse(s, false, false), Free(_)));
    let req = Request {
        context: vec![],
        goal: s.into(),
        mode: Mode::Route,
        model: "haiku".into(),
        personality: String::new(),
        agents: 1,
        speak: true,
    };
    let mut tasks = vec![Goal {
        goal: "Build".into(),
        mode: Mode::Code,
        agents: 5,
        app: String::new(),
    }];
    for a in ["Mail", "Safari", "Notes", "X"] {
        tasks.push(Goal {
            goal: "Read".into(),
            app: a.into(),
            mode: Mode::Control,
            agents: 1,
        });
    }
    let got = expand(&req, &tasks).unwrap();
    assert_eq!(got.iter().map(|(r, _)| r.agents).sum::<u8>(), 9);
    assert_eq!(got[2].1, "Safari");
    tasks[1].mode = Mode::Route;
    assert!(expand(&req, &tasks).is_err());
    tasks[1].mode = Mode::Chat;
    tasks[1].agents = 7;
    assert!(expand(&req, &tasks).is_err());
    assert!(expand(&req, &[]).is_err());
}
#[test]
fn patch_stays_separate() {
    let root = std::env::temp_dir().join(format!("flash-patch-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.ts"), "hello\nworld\n").unwrap();
    let patch = "--- a/a.ts\n+++ b/a.ts\n@@ -1,2 +1,2 @@\n hello\n-world\n+Mars\n";
    let files = materialize(&root, patch).unwrap();
    assert_eq!(files[0].1, "hello\nMars\n");
    assert!(materialize(&root, &patch.replace("world", "changed")).is_err());
    assert!(materialize(&root, &patch.replace("a.ts", "../outside.ts")).is_err());
    assert!(materialize(&root, &patch.replace("a.ts", ".git/config.ts")).is_err());
    assert!(materialize(&root, &patch.replace("a.ts", "secrets.env")).is_err());
    assert!(materialize(&root, "--- /dev/null\n+++ b/new.ts\n@@ -0,0 +1 @@\n+Hello").is_ok());
    assert_eq!(
        std::fs::read_to_string(root.join("a.ts")).unwrap(),
        "hello\nworld\n"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn spoken_launch_variants_preserve_intent() {
    for prefix in ["", "hey flash, ", "Flash "] {
        for request in [
            "can you open",
            "could you please launch",
            "please open up",
            "would you open",
        ] {
            for suffix in ["", " for me", " please", ", please"] {
                let input = format!("{prefix}{request} Safari{suffix}?");
                assert_eq!(
                    parse(&input, false, false),
                    Local("launch".into(), "Safari".into()),
                    "{input}"
                );
                assert_eq!(parse(&input, true, false), Text(input.clone()));
                assert_eq!(parse(&input, false, true), Ignore);
            }
        }
    }
    for input in [
        "can you open Safari and check mail",
        "don't open Safari",
        "can you open Safari then quit",
    ] {
        assert!(matches!(parse(input, false, false), Free(_)), "{input}");
    }
}

#[test]
fn digit_sequences_round_trip() {
    let words = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    for id in 0..10000 {
        let spoken = id
            .to_string()
            .bytes()
            .map(|c| words[(c - b'0') as usize])
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(number(&spoken), Some(id), "{spoken}");
    }
    assert_eq!(number("twenty five"), Some(25));
}

#[test]
fn independent_goal_count_and_worker_budget_are_separate() {
    let req = Request {
        context: vec![],
        goal: "several tasks".into(),
        mode: Mode::Route,
        model: "haiku".into(),
        personality: String::new(),
        agents: 1,
        speak: true,
    };
    for count in 1..=16 {
        for agents in 1..=8 {
            let tasks: Vec<_> = (0..count)
                .map(|i| Goal {
                    goal: format!("Review {i}"),
                    mode: Mode::Code,
                    agents,
                    app: String::new(),
                })
                .collect();
            assert_eq!(
                expand(&req, &tasks).is_ok(),
                count <= 10 && count * agents <= 15,
                "{count} x {agents}"
            );
        }
    }
}

#[test]
fn explicit_chrome_search_uses_the_requested_browser() {
    let utterance = "Search Chrome for clean energy";
    assert_eq!(
        parse(utterance, false, false),
        Local("chrome".into(), "clean energy".into())
    );
    assert_eq!(parse(utterance, true, false), Text(utterance.into()));
    assert_eq!(parse(utterance, false, true), Ignore);
    assert!(matches!(
        parse("search Chrome for clean energy then email it", false, false),
        Free(_)
    ));
}

#[test]
fn requests_for_navigation_are_not_literal_app_names() {
    for phrase in ["Open a new tab", "Open new tab", "Open another tab"] {
        assert_eq!(
            parse(phrase, false, false),
            Local("key".into(), "new tab".into()),
            "{phrase}"
        );
    }
    for phrase in [
        "Open Flash at login",
        "Open the current document",
        "Open my last tab",
        "Open Calendar if safe",
    ] {
        assert!(matches!(parse(phrase, false, false), Free(_)), "{phrase}");
    }
}

#[test]
fn grounded_controls_and_explicit_content_keep_distinct_authority() {
    for (phrase, kind, label) in [
        ("click Export", "activate_label", "Export"),
        ("Point to Save", "point_label", "Save"),
        ("Focus the message box", "focus_label", "message box"),
        ("Open Google Drive", "web", "google drive"),
        ("Visit Wikipedia", "web", "wikipedia"),
        ("Open ChatGPT", "web", "chatgpt"),
        ("Open Google Docs", "web", "google docs"),
    ] {
        assert_eq!(
            parse(phrase, false, false),
            Local(kind.into(), label.into()),
            "{phrase}"
        );
        assert_eq!(parse(phrase, true, false), Text(phrase.into()));
        assert_eq!(parse(phrase, false, true), Ignore);
    }
    for phrase in [
        "click Save then exit",
        "click the first checkbox",
        "click Save if active",
        "click OK and email it",
        "click Delete while I work",
        "focus Next or Continue",
    ] {
        assert!(matches!(parse(phrase, false, false), Free(_)), "{phrase}");
    }
}

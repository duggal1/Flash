use super::{json, Mac};

fn window(app: &str, title: &str, rows: serde_json::Value) -> Mac {
    let mut mac = Mac::default();
    mac.load(&json!({"app":app,"title":title,"items":rows}));
    mac
}

#[test]
fn events_require_a_time_and_can_be_changed_or_cancelled() {
    let mut m = window(
        "Calendar",
        "Today",
        json!([["button", "New Event"], ["text", "08:15 Check in"]]),
    );
    m.press_kind("button", "New Event");
    m.type_("Briefing");
    m.press_kind("button", "Done");
    assert!(m
        .items
        .iter()
        .any(|v| v[1] == "Enter the title and start time"));
    m.press_kind("field", "Starts");
    m.type_("14:00");
    m.press_kind("checkbox", "Private");
    m.press_kind("button", "Done");
    assert!(m.items.iter().any(|v| v[1] == "14:00 Briefing · Private"));
    m.press_kind("text", "08:15 Check in");
    m.press_kind("button", "Cancel");
    assert!(m.items.iter().any(|v| v[1] == "08:15 Check in"));
    m.press_kind("text", "08:15 Check in");
    m.press_kind("field", "Starts");
    m.key("cmd+a");
    m.type_("09:15");
    m.press_kind("button", "Done");
    assert!(m.items.iter().any(|v| v[1] == "09:15 Check in"));
    assert!(!m.items.iter().any(|v| v[1] == "08:15 Check in"));
}

#[test]
fn drafts_are_private_to_each_conversation() {
    let mut m = window(
        "Google Chrome",
        "Messages",
        json!([["text", "Li: hello"], ["text", "Al: welcome"]]),
    );
    m.press_kind("text", "Li: hello");
    m.type_("First draft");
    m.press_kind("text", "Al: welcome");
    assert_eq!(m.value("Message to Al"), "");
    m.type_("Other draft");
    m.press_kind("text", "Li: hello");
    assert_eq!(m.value("Message to Li"), "First draft");
    assert!(!m.read().to_string().contains("Other draft"));
}

#[test]
fn terminal_clear_and_keyboard_aliases_act_on_the_actual_selection() {
    let mut m = window(
        "Terminal",
        "Shell",
        json!([["field", "Terminal input", ""], ["text", "a long output"]]),
    );
    m.key("cmd+k");
    assert!(!m.read().to_string().contains("long output"));
    m.load(&json!({"app":"Finder","title":"Documents","items":[["row","one"],["row","two (selected)"]]}));
    m.key("cmd+alt+c");
    assert_eq!(m.clipboard.as_deref(), Some("~/Documents/two"));
    m.key("cmd+backspace");
    assert_eq!(m.trash, ["two"]);
    assert_eq!(m.items, json!([["row", "one"]]).as_array().unwrap().clone());
    m.key("cmd+z");
    assert!(m.trash.is_empty());
    assert!(m.items.iter().any(|i| i[1] == "two"));
}

#[test]
fn filter_export_and_remove_duplicates_operate_on_values() {
    let mut m = window(
        "Google Chrome",
        "Sheets",
        json!([
            ["button", "Filter"],
            ["button", "File"],
            ["button", "Remove duplicates"],
            ["text", "Row 1: Email | Status"],
            ["text", "Row 2: a | inactive"],
            ["text", "Row 3: b | active"],
            ["text", "Row 4: b | active"]
        ]),
    );
    m.press_kind("button", "Filter");
    m.press_kind("button", "active");
    assert!(!m.rows().iter().any(|i| i.1 == "Row 2: a | inactive"));
    assert!(m.rows().iter().any(|i| i.1 == "Row 3: b | active"));
    m.press_kind("button", "Remove duplicates");
    m.press_kind("button", "Compare Email");
    m.press_kind("button", "File");
    m.press_kind("button", "Comma separated values (.csv)");
    assert_eq!(
        m.downloads["Sales.csv"],
        "\"Email\",\"Status\"\n\"b\",\"active\""
    );
    m.press_kind("button", "Remove filter");
    assert!(m.rows().iter().any(|i| i.1 == "Row 2: a | inactive"));
    assert_eq!(
        m.rows()
            .iter()
            .filter(|i| i.1.contains("b | active"))
            .count(),
        1
    );
}

#[test]
fn sheet_edits_preserve_other_columns() {
    let mut m = window(
        "Google Chrome",
        "Sheets",
        json!([
            ["field", "Name box", "C1"],
            ["text", "Row 1: Product | Units"],
            ["text", "Row 2: Bread | 3"]
        ]),
    );
    m.press_kind("field", "Name box");
    m.key("return");
    m.type_("Price\n12");
    assert!(m.items.iter().any(|i| i[1] == "Row 2: Bread | 3 | 12"));
}

#[test]
fn subtitles_and_transcript_visible_after_interaction() {
    let mut m = window(
        "Google Chrome",
        "YouTube",
        json!([
            ["button", "Settings"],
            ["button", "Show transcript"],
            ["button", "Subtitles/closed captions"]
        ]),
    );
    assert!(!m.read().to_string().contains("English"));
    for label in ["Settings", "Subtitles", "English", "Show transcript"] {
        m.press_kind("button", label);
    }
    let text = m.read().to_string();
    assert!(text.contains("Captions: English") && text.contains("1:24"));
}

#[test]
fn send_requires_a_recipient_and_undo_restores_the_draft_once() {
    let mut m = window(
        "Google Chrome",
        "Compose - Gmail",
        json!([
            ["field", "To", ""],
            ["field", "Message body", "Hello"],
            ["button", "Send"]
        ]),
    );
    m.press_kind("button", "Send");
    assert!(m.sent_draft.is_none());
    m.press_kind("field", "To");
    m.type_("test@example.com");
    m.press_kind("button", "Send");
    assert_eq!(m.title, "Sent - Gmail");
    assert_eq!(m.value("Message body"), "");
    m.press_kind("button", "Undo");
    assert_eq!(m.value("Message body"), "Hello");
    assert_eq!(m.value("To"), "test@example.com");
    assert!(m.sent_draft.is_none());
}

#[test]
fn labels_apply_only_to_selected_mail() {
    let mut m = window(
        "Google Chrome",
        "Inbox - Gmail",
        json!([
            ["checkbox", "Select A"],
            ["checkbox", "Select B"],
            ["checkbox", "Receipts"],
            ["button", "Apply"]
        ]),
    );
    for name in ["Select B", "Receipts"] {
        m.press_kind("checkbox", name);
    }
    m.press_kind("button", "Apply");
    assert!(m.items.iter().any(|i| i[1] == "Select A"));
    assert!(m.items.iter().any(|i| i[1] == "Select B · Receipts"));
}

#[test]
fn settings_close_and_system_permission_panes_are_distinct() {
    let mut m = window(
        "Flash",
        "Settings",
        json!([["button", "Show permission helper"]]),
    );
    m.press_kind("button", "Show permission helper");
    m.press_kind("button", "Open Microphone settings");
    assert_eq!(m.title, "Privacy & Security · Microphone");
    assert!(m.items.iter().any(|i| i[1] == "Flash (checked)"));
    let mut m = window("Flash", "Settings", json!([]));
    let original = m.window;
    m.key("cmd+w");
    assert_ne!(m.window, original);
    assert_eq!(m.title, "Desktop");
}

#[test]
fn repeated_video_search_keeps_one_current_address() {
    let mut m = window(
        "Google Chrome",
        "YouTube",
        json!([["field", "Address and search bar", "youtube.com"]]),
    );
    for q in ["green", "blue"] {
        m.open(&format!("https://youtube.com/results?search_query={q}"));
    }
    assert_eq!(
        m.items
            .iter()
            .filter(|i| i[1] == "Address and search bar")
            .count(),
        1
    );
    assert!(m.value("Address and search bar").ends_with("=blue"));
}

#[test]
fn switching_apps_keeps_the_draft_only_within_the_same_case() {
    let mut m = window("Notes", "Draft", json!([["field", "Body", "Notes"]]));
    m.press_kind("field", "Body");
    m.type_(" here");
    m.open("https://example.com/a");
    m.open("https://example.com/b");
    m.key("cmd+tab");
    assert_eq!(m.value("Body"), "Notes here");
    m.type_(" still");
    m.key("cmd+tab");
    assert_eq!(m.app, "Google Chrome");
    m.open("Notes");
    assert_eq!(m.value("Body"), "Notes here still");
    m.load(&json!({"app":"Finder","title":"Desktop","items":[]}));
    m.key("cmd+tab");
    assert_eq!(m.app, "Finder");
}

#[test]
fn find_and_replace_stay_in_the_document() {
    let mut m = window(
        "TextEdit",
        "Draft.txt",
        json!([["field", "Text body", "A fox and a fox"]]),
    );
    m.key("cmd+f");
    m.type_("fox");
    m.key("return");
    assert_eq!(m.selection.as_deref(), Some("fox"));
    assert_eq!(m.title, "Draft.txt");
    m.press_kind("button", "Replace");
    m.press_kind("field", "Replace with");
    m.type_("cat");
    m.press_kind("button", "Replace All");
    m.key("escape");
    assert_eq!(m.value("Text body"), "A cat and a cat");
    assert_eq!(m.focus.as_deref(), Some("Text body"));
    assert_eq!(m.items.len(), 1);
}

#[test]
fn archive_and_snooze_only_remove_the_selected_conversations() {
    for action in ["Archive", "Monday, 08:00"] {
        let mut m = window(
            "Google Chrome",
            "Inbox - Gmail",
            json!([
                ["field", "Search mail", ""],
                ["text", "ABC: Original"],
                ["text", "AB: One"],
                ["text", "AC: Two"],
                ["checkbox", "Select AB"],
                ["checkbox", "Select AC"],
                ["checkbox", "Select ABC"],
                ["button", action]
            ]),
        );
        m.press_kind("checkbox", "Select AB");
        m.press_kind("checkbox", "Select AC");
        m.press_kind("button", action);
        assert!(!m
            .items
            .iter()
            .any(|i| i[1] == "AB: One" || i[1] == "AC: Two"));
        assert!(m.items.iter().any(|i| i[1] == "ABC: Original"));
        assert!(m.items.iter().any(|i| i[1] == "Select ABC"));
        assert!(m.items.iter().any(|i| i[1]
            .as_str()
            .is_some_and(|s| s.starts_with("2 conversations"))));
    }
}

#[test]
fn new_documents_are_blank_and_tables_have_independent_cells() {
    let mut m = window(
        "Google Chrome",
        "Old - Google Docs",
        json!([["field", "Document body", "Old"]]),
    );
    m.open("https://docs.google.com/document/u/0/create");
    assert_eq!(m.value("Document body"), "");
    m.type_("First\nSecond");
    m.key("cmd+shift+8");
    assert_eq!(m.value("Document body"), "• First\nSecond");
    for b in ["Insert", "Table", "2 by 2"] {
        m.press_kind("button", b);
    }
    m.type_("Key\tValue\tName\tFirst");
    assert_eq!(m.value("Cell 1,1"), "Key");
    assert_eq!(m.value("Cell 2,2"), "First");
    assert_eq!(m.value("Document body"), "• First\nSecond");
}

#[test]
fn sort_preserves_rows_and_split_keeps_adjacent_data() {
    let mut m = window(
        "Google Chrome",
        "Data - Google Sheets",
        json!([
            ["field", "Name box", "A:A"],
            ["button", "Sort"],
            ["button", "Split text to columns"],
            ["text", "Row 1: Customer | Value | Date"],
            ["text", "Row 2: Jane Doe | 50 | 2026-01-01"],
            ["text", "Row 3: Sun Lau | -3 | 2026-02-12"]
        ]),
    );
    for b in ["Sort", "Sort Date Z to A", "Split text to columns", "Space"] {
        m.press_kind("button", b);
    }
    assert!(m
        .items
        .iter()
        .any(|i| i[1] == "Row 2: Sun | Lau | -3 | 2026-02-12"));
    assert!(m
        .items
        .iter()
        .any(|i| i[1] == "Row 3: Jane | Doe | 50 | 2026-01-01"));
}

#[test]
fn protection_requires_a_range_and_an_explicit_permission() {
    let mut m = window(
        "Google Chrome",
        "Data - Google Sheets",
        json!([
            ["field", "Name box", "B2:B3"],
            ["button", "Protect range"],
            ["text", "Row 1: Name | Total"],
            ["text", "Row 2: Sun | =SUM(A:A)"]
        ]),
    );
    m.press_kind("button", "Protect range");
    m.press_kind("button", "Set permissions");
    assert!(!m.items.iter().any(|i| i[1]
        .as_str()
        .is_some_and(|s| s.contains("Protected ranges"))));
    m.press_kind("button", "Only you");
    assert!(m
        .items
        .iter()
        .any(|i| i[1] == "Protected ranges · B2:B3 · Only you"));
    assert!(m.items.iter().any(|i| i[1] == "Row 2: Sun | =SUM(A:A)"));
}

#[test]
fn finder_creates_a_folder_and_searches_existing_rows() {
    let mut m = window(
        "Finder",
        "Documents",
        json!([
            ["button", "New Folder"],
            ["field", "Search", ""],
            ["row", "My letter.pdf"],
            ["row", "Budget.xlsx"]
        ]),
    );
    m.press_kind("button", "New Folder");
    m.type_("Reports\n");
    assert!(m.items.iter().any(|i| i[1] == "Reports (selected)"));
    m.key("cmd+f");
    m.type_("kind:pdf\n");
    assert!(m.items.iter().any(|i| i[1] == "My letter.pdf"));
    assert!(!m.items.iter().any(|i| i[1] == "Budget.xlsx"));
}

#[test]
fn terminal_history_comes_from_its_own_session() {
    let mut m = window(
        "Terminal",
        "project",
        json!([
            ["field", "Terminal input", ""],
            ["text", "~/project % echo first"]
        ]),
    );
    m.press_kind("field", "Terminal input");
    m.type_("history\n");
    assert_eq!(m.value("Terminal input"), "");
    assert!(m.items.iter().any(|i| i[1] == "1  echo first"));
}

#[test]
fn interrupt_stops_the_foreground_job_and_compression_preserves_the_source() {
    let mut m = window(
        "Terminal",
        "project",
        json!([
            ["text", "Foreground process: tail"],
            ["field", "Terminal input", ""]
        ]),
    );
    m.key("ctrl+c");
    assert!(!m.items.iter().any(|i| i[1] == "Foreground process: tail"));
    assert!(m.items.iter().any(|i| i[1] == "~/project %"));
    let mut m = window(
        "Finder",
        "Documents",
        json!([
            ["button", "Compress"],
            ["row", "Sketches, folder (selected)"],
            ["row", "Sketches.zip"]
        ]),
    );
    m.press_kind("button", "Compress");
    for item in [
        "Sketches, folder (selected)",
        "Sketches.zip",
        "Sketches 2.zip",
    ] {
        assert!(m.items.iter().any(|i| i[1] == item));
    }
}

#[test]
fn opening_a_local_search_result_exposes_the_study_and_media_controls_toggle() {
    let mut m = window("Google Chrome", "New tab", json!([]));
    m.open("https://www.google.com/search?q=interface");
    let study = "Field notes on interface feedback";
    assert!(m.items.iter().any(|i| i[0] == "link" && i[1] == study));
    m.press_kind("link", study);
    assert!(m
        .items
        .iter()
        .any(|i| i[1].as_str().is_some_and(|s| s.contains("20 participants"))));
    m.open("https://music.youtube.com/");
    m.press_kind("button", "Play");
    assert!(m.items.iter().any(|i| i[1] == "Pause"));
    m.press_kind("button", "Pause");
    assert!(m.items.iter().any(|i| i[1] == "Play"));
}

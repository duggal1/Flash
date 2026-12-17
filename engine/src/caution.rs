//! What Flash asks about by itself, even when the model did not. Anything reversible just runs.
use serde_json::Value;

/// Money leaves, or something is erased for good. Nothing else is ever asked about.
const WORDS: &[&str] = &[
    "bid", "buy", "checkout", "donate", "erase", "pay", "purchase", "rent", "sell", "trade", "transfer", "withdraw",
];
const STEMS: &[&str] = &["purchas", "uninstall"];
const PHRASES: &[&str] = &["empty trash", "delete permanently", "delete forever", "book now", "place order", "place bid", "confirm purchase", "confirm payment"];

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}
fn any(list: &[&str], text: &str) -> bool {
    words(text).iter().any(|w| list.contains(&w.as_str()))
}

/// The control under a click, as Accessibility describes it. Text in a page or a row is not a button.
pub(crate) fn click(spot: &Value) -> Option<String> {
    let get = |key: &str| spot[key].as_str().unwrap_or_default();
    let label = get("label").trim();
    if !matches!(get("role"), "AXButton" | "AXMenuItem" | "AXLink" | "AXCheckBox" | "AXMenuButton"
        | "AXRadioButton" | "AXPopUpButton" | "AXTab" | "AXDisclosureTriangle")
        || label.chars().count() > 60
    {
        return None;
    }
    let found = words(label);
    let joined = found.join(" ");
    let final_step = found.iter().any(|w| {
        WORDS.contains(&w.as_str()) || STEMS.iter().any(|stem| w.starts_with(stem))
    }) || PHRASES.iter().any(|p| joined.contains(p));
    // A link such as "Posts" or "Order history" only navigates.
    let navigates = get("role") == "AXLink" && found.len() > 2;
    (final_step && !navigates).then(|| format!("press {label} in {}", get("app")))
}
/// Quitting never needs a question.
pub(crate) fn quit(_: &str) -> Option<String> {
    None
}
/// Letting go over the Trash.
pub(crate) fn drop(spot: &Value) -> Option<String> {
    any(&["trash", "bin"], spot["label"].as_str().unwrap_or_default()).then(|| "move this to the Trash".into())
}
/// A yes to "Send this to Mom?" covers pressing Send, and nothing of another kind.
pub(crate) fn covers(question: &str, what: &str) -> bool {
    let stem = |w: &String| w.chars().take(4).collect::<String>();
    let asked: Vec<String> = words(question).iter().map(stem).collect();
    let label = what.strip_prefix("press ").and_then(|w| w.rsplit_once(" in ")).map_or(what, |w| w.0);
    words(label).iter().any(|w| w.len() > 2 && !matches!(w.as_str(), "this" | "the") && asked.contains(&stem(w)))
}

/// Keys never need a question: they asked for the message to be sent or the command to run.
pub(crate) fn key(_: &str, _: &Value) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn button(label: &str) -> Value {
        json!({"role":"AXButton","label":label,"app":"Google Chrome"})
    }
    #[test]
    fn only_money_and_erasing_interrupt() {
        for label in [
            "Compose", "Search", "Play", "Next", "Reply", "Save", "Close", "Continue", "OK", "Share", "New Tab", "Like",
            "Follow", "Export", "Run", "Send", "Post", "Sign in", "Submit", "Delete", "Subscribe", "Log out", "Install",
        ] {
            assert_eq!(click(&button(label)), None, "{label}");
        }
        for label in ["Place order", "Pay $20", "Buy now", "Uninstall", "Empty Trash", "Delete permanently", "Transfer funds"] {
            assert!(click(&button(label)).is_some(), "{label}");
        }
        assert_eq!(click(&json!({"role":"AXLink","label":"How to buy a house today","app":"Safari"})), None);
        assert_eq!(click(&json!({})), None);
    }
    #[test]
    fn a_yes_covers_only_what_was_asked() {
        assert!(covers("Send this to Mom?", "press Send in Messages"));
        assert!(covers("Send this to Mom?", "send this in Messages"));
        assert!(covers("Delete old.txt?", "press Delete in Finder"));
        assert!(!covers("Send this to Mom?", "press Delete in Mail"));
        assert!(!covers("Open this page?", "press Buy now in Google Chrome"));
        assert!(drop(&json!({"label":"Trash"})).is_some() && drop(&json!({"label":"Downloads"})).is_none());
    }
    #[test]
    fn keys_never_ask() {
        let at = json!({"app":"Messages","window":"Mom","role":"AXTextField","label":"iMessage"});
        for combo in ["return", "cmd+return", "enter", "cmd+delete"] {
            assert_eq!(key(combo, &at), None, "{combo}");
        }
    }
}

//! What Claude Code is told to answer changes only on purpose, not by a newer version of a crate.

use lodestone_planner::answer;
use serde_json::{Map, Value};

/// The schemas as they are kept. When one is changed on purpose, the test says the new text.
const KEPT: &str = include_str!("schemas.json");

fn schemas() -> Vec<(&'static str, String)> {
    vec![
        ("size", answer::size_schema()),
        ("questions", answer::questions_schema()),
        ("documents", answer::documents_schema()),
        ("roadmap", answer::roadmap_schema()),
        ("review", answer::review_schema()),
        ("purposes", answer::purposes_schema()),
        ("git_words", answer::git_words_schema()),
        ("understood", answer::understood_schema()),
        ("reply", answer::reply_schema()),
        ("safety", answer::safety_schema()),
        ("explained", answer::explained_schema()),
        ("rules", answer::rules_schema()),
        ("lines", answer::lines_schema()),
        ("notes", answer::notes_schema()),
        ("watch", answer::watch_schema()),
        ("proposals", answer::proposals_schema()),
        ("alignment", answer::alignment_schema()),
        ("change_set", answer::change_set_schema()),
        ("research", answer::research_schema()),
        ("design", answer::design_schema()),
    ]
}

#[test]
fn the_schemas_are_those_that_were_kept() {
    let kept: Map<String, Value> = serde_json::from_str(KEPT).unwrap();
    let now = schemas();
    // As text, so that the order and every number count too.
    let changed: Vec<String> = now
        .iter()
        .filter(|(name, text)| kept.get(*name).map(Value::to_string).as_ref() != Some(text))
        .map(|(name, text)| format!("SCHEMA {name} {text}"))
        .collect();
    assert!(changed.is_empty(), "changed:\n{}", changed.join("\n"));
    assert_eq!(kept.len(), now.len(), "a kept schema is not used any more");
}

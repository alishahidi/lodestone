//! Characters that nobody sees. A model reads them, and they can turn the words around that a person reads.

use lodestone_domain::ProposalDraft;
use serde_json::Value;

/// Whether a character shows nothing and changes what the others say: it turns the direction, or is a hidden copy of a
/// letter. The joiners stay: Persian and some emoji need them.
fn is_hidden(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{200b}' | '\u{2060}'..='\u{2064}' | '\u{feff}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        | '\u{e0000}'..='\u{e007f}')
}

/// A text without the characters that nobody sees.
pub(crate) fn visible(text: &str) -> String {
    text.chars().filter(|c| !is_hidden(*c)).collect()
}

/// A proposal without them, and whether there were any. The words that stand in the library now stay as they are:
/// they would not be found any more.
pub(crate) fn visible_draft(draft: ProposalDraft) -> (ProposalDraft, bool) {
    let Ok(mut value) = serde_json::to_value(&draft) else {
        return (draft, false);
    };
    if !clean(&mut value) {
        return (draft, false);
    }
    match serde_json::from_value(value) {
        Ok(clean) => (clean, true),
        Err(_) => (draft, false),
    }
}

fn clean(value: &mut Value) -> bool {
    match value {
        Value::String(text) => {
            let is_bad = text.contains(is_hidden);
            if is_bad {
                *text = visible(text);
            }
            is_bad
        }
        Value::Array(all) => all.iter_mut().fold(false, |bad, v| clean(v) | bad),
        Value::Object(all) => {
            let read = |name: &str| ["old", "stays_text"].contains(&name);
            let all = all.iter_mut().filter(|(name, _)| !read(name));
            all.fold(false, |bad, (_, v)| clean(v) | bad)
        }
        _ => false,
    }
}

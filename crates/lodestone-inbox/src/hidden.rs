//! Takes the characters that nobody sees out of a proposal.

use lodestone_domain::text::{is_hidden, visible};
use lodestone_domain::ProposalDraft;
use serde_json::Value;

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

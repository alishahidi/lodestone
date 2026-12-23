//! Takes the characters that nobody sees out of a proposal.

use lodestone_domain::text::make_visible;
use lodestone_domain::ProposalDraft;

/// A proposal without them, and whether there were any. The words that stand in the library now stay as they are:
/// they would not be found any more.
pub(crate) fn visible_draft(draft: ProposalDraft) -> (ProposalDraft, bool) {
    let Ok(mut value) = serde_json::to_value(&draft) else {
        return (draft, false);
    };
    if !make_visible(&mut value, &["old", "stays_text"]) {
        return (draft, false);
    }
    match serde_json::from_value(value) {
        Ok(clean) => (clean, true),
        Err(_) => (draft, false),
    }
}

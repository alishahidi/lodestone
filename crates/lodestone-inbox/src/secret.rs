//! Proposals become files that are committed, so no secret may stand in one.

use lodestone_context::secrets::mask;
use lodestone_domain::{Addition, ProposalDraft};
use lodestone_library::find_secret;

/// What stands in the place of a secret that was taken out of the material.
const HIDDEN: &str = "[hidden]";

/// Whether something that would be written holds a secret, or the word that stands for one.
pub(crate) fn has_secret(draft: &ProposalDraft) -> bool {
    let bad = |text: &str| text.contains(HIDDEN) || mask(text) != text;
    let adds = match &draft.adds {
        Addition::Nothing => false,
        Addition::Item { body, .. } => {
            find_secret(body).is_some()
                || serde_json::to_string(body).is_ok_and(|all| all.contains(HIDDEN))
        }
        Addition::Decision { why, .. } => bad(why),
        Addition::Task {
            description,
            done_when,
            ..
        } => bad(description) || done_when.iter().any(|line| bad(line)),
        Addition::Link { note, .. } => bad(note),
    };
    adds || draft.edits.iter().any(|e| bad(&e.new))
}

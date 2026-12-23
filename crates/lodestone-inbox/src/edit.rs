//! What the user changes in a proposal before accepting it.

use lodestone_context::secrets::mask;
use lodestone_domain::{Proposal, ProposalDraft};
use lodestone_store::{Store, StoreError};

use crate::hidden::visible_draft;
use crate::secret::has_secret;

/// Keeps a proposal as the user changed it. Where it comes from stays as it was. Whether it still fits the
/// library is for the review to say.
pub async fn edit_proposal(
    store: &Store,
    id: &str,
    new: ProposalDraft,
) -> Result<Proposal, StoreError> {
    let old = store.get_proposal(id).await?;
    let (new, _) = visible_draft(new);
    let changed = old.draft.changed_to(new).map_err(StoreError::Invalid)?;
    if has_secret(&changed) || mask(&changed.title) != changed.title {
        let why = "This looks like it holds a secret, or the place of one that was hidden. Write ${NAME} \
                   instead, and keep the value in your environment.";
        return Err(StoreError::Invalid(why.into()));
    }
    store.edit_proposal(id, &changed).await?;
    store.get_proposal(id).await
}

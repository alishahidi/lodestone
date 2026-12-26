//! The Inbox of a workspace: what was dropped, and the proposals that were made of it.

use lodestone_domain::inbox::NOTHING_FOUND;
use lodestone_domain::{
    InboxDrop, InboxKind, InboxState, Material, MaterialContent, Proposal, ProposalDraft,
    ProposalState,
};
use sqlx::SqliteConnection;

use crate::rows::{from_json, parse, to_json};
use crate::{new_id, now_ms, Store, StoreError, StoreResult, MAX_NAME_CHARS};

/// Something new for the Inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDrop {
    /// What it is about.
    pub kind: InboxKind,
    /// What to call it. A long name is cut.
    pub name: String,
    /// Its parts, without secrets.
    pub material: Vec<Material>,
    /// What the user should know about it.
    pub notes: Vec<String>,
}

struct DropRow {
    id: String,
    workspace_id: String,
    kind: String,
    name: String,
    state: String,
    notes: String,
    problem: Option<String>,
    proposals: i64,
    open: i64,
    created_at: i64,
    updated_at: i64,
}

impl DropRow {
    fn into_drop(self) -> StoreResult<InboxDrop> {
        Ok(InboxDrop {
            kind: parse(&self.kind)?,
            state: parse(&self.state)?,
            notes: from_json("inbox_drops.notes", &self.notes)?,
            id: self.id,
            workspace_id: self.workspace_id,
            name: self.name,
            problem: self.problem,
            proposals: self.proposals,
            open: self.open,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

struct ProposalRow {
    id: String,
    drop_id: String,
    state: String,
    draft: String,
    created_at: i64,
    updated_at: i64,
}

impl ProposalRow {
    fn into_proposal(self) -> StoreResult<Proposal> {
        Ok(Proposal {
            state: parse(&self.state)?,
            draft: from_json("inbox_proposals.draft", &self.draft)?,
            id: self.id,
            drop_id: self.drop_id,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

impl Store {
    /// Keeps something that was dropped into the Inbox of a workspace. Nobody has read it yet.
    pub async fn add_drop(&self, workspace_id: &str, new: &NewDrop) -> StoreResult<InboxDrop> {
        self.get_workspace(workspace_id).await?;
        if new.material.is_empty() {
            return Err(StoreError::Invalid("There is nothing to read.".into()));
        }
        let name: String = new.name.trim().chars().take(MAX_NAME_CHARS).collect();
        let notes = to_json("inbox_drops.notes", &new.notes)?;
        let (id, kind, now) = (new_id(), new.kind.as_str(), now_ms());
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "INSERT INTO inbox_drops (id, workspace_id, kind, name, notes, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            id,
            workspace_id,
            kind,
            name,
            notes,
            now,
            now
        )
        .execute(&mut *tx)
        .await?;
        for (place, part) in (0_i64..).zip(&new.material) {
            let (media_type, content) = match &part.content {
                MaterialContent::Text(text) => (None, text.as_bytes()),
                MaterialContent::File { media_type, bytes } => (Some(media_type), &bytes[..]),
            };
            sqlx::query!(
                "INSERT INTO inbox_material (drop_id, place, name, media_type, content)
                 VALUES (?, ?, ?, ?, ?)",
                id,
                place,
                part.name,
                media_type,
                content
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        self.get_drop(&id).await
    }

    /// The drop that stands for the library itself: the one that waits, or a new one. Nobody has read a new one yet.
    pub async fn library_drop(&self, workspace_id: &str) -> StoreResult<InboxDrop> {
        self.get_workspace(workspace_id).await?;
        let (kind, done) = (InboxKind::Alignment.as_str(), InboxState::Done.as_str());
        let mut tx = self.begin_write().await?;
        let waiting = sqlx::query_scalar!(
            "SELECT id FROM inbox_drops WHERE workspace_id = ? AND kind = ? AND state != ?
             ORDER BY created_at DESC LIMIT 1",
            workspace_id,
            kind,
            done
        );
        if let Some(id) = waiting.fetch_optional(&mut *tx).await? {
            drop(tx);
            return self.get_drop(&id).await;
        }
        let items = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "n!: i64" FROM library_items WHERE workspace_id = ?"#,
            workspace_id
        );
        if items.fetch_one(&mut *tx).await? == 0 {
            return Err(StoreError::Invalid("The library is still empty.".into()));
        }
        let (id, now) = (new_id(), now_ms());
        sqlx::query!(
            "INSERT INTO inbox_drops (id, workspace_id, kind, name, created_at, updated_at)
             VALUES (?, ?, ?, 'Align everything', ?, ?)",
            id,
            workspace_id,
            kind,
            now,
            now
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.get_drop(&id).await
    }

    /// One drop.
    pub async fn get_drop(&self, id: &str) -> StoreResult<InboxDrop> {
        let row = sqlx::query_as!(
            DropRow,
            r#"SELECT d.id, d.workspace_id, d.kind, d.name, d.state, d.notes, d.problem,
                (SELECT COUNT(*) FROM inbox_proposals p WHERE p.drop_id = d.id) AS "proposals!: i64",
                (SELECT COUNT(*) FROM inbox_proposals p WHERE p.drop_id = d.id AND p.state = 'open')
                    AS "open!: i64",
                d.created_at, d.updated_at
               FROM inbox_drops d WHERE d.id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("drop", id))?;
        row.into_drop()
    }

    /// Everything in the Inbox of a workspace, newest first, also what is done.
    pub async fn list_drops(&self, workspace_id: &str) -> StoreResult<Vec<InboxDrop>> {
        let rows = sqlx::query_as!(
            DropRow,
            r#"SELECT d.id, d.workspace_id, d.kind, d.name, d.state, d.notes, d.problem,
                (SELECT COUNT(*) FROM inbox_proposals p WHERE p.drop_id = d.id) AS "proposals!: i64",
                (SELECT COUNT(*) FROM inbox_proposals p WHERE p.drop_id = d.id AND p.state = 'open')
                    AS "open!: i64",
                d.created_at, d.updated_at
               FROM inbox_drops d WHERE d.workspace_id = ? ORDER BY d.created_at DESC, d.id DESC"#,
            workspace_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(DropRow::into_drop).collect()
    }

    /// What was dropped, part by part. Nothing once every proposal is decided.
    pub async fn drop_material(&self, id: &str) -> StoreResult<Vec<Material>> {
        let rows = sqlx::query!(
            "SELECT name, media_type, content FROM inbox_material WHERE drop_id = ? ORDER BY place",
            id
        )
        .fetch_all(&self.pool)
        .await?;
        let parts = rows.into_iter().map(|r| Material {
            name: r.name,
            content: match r.media_type {
                // Only text gets in without a type.
                None => MaterialContent::Text(String::from_utf8_lossy(&r.content).into_owned()),
                Some(media_type) => MaterialContent::File {
                    media_type,
                    bytes: r.content,
                },
            },
        });
        Ok(parts.collect())
    }

    /// Says why a drop could not be read. It can be tried again.
    pub async fn set_drop_problem(&self, id: &str, problem: &str) -> StoreResult<()> {
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE inbox_drops SET problem = ?, updated_at = ? WHERE id = ?",
            problem,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("drop", id));
        }
        Ok(())
    }

    /// Keeps what was made of a drop that nobody had read yet, with more for the user to know.
    pub async fn save_proposals(
        &self,
        drop_id: &str,
        drafts: &[ProposalDraft],
        notes: &[String],
    ) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        let before = sqlx::query!("SELECT state, notes FROM inbox_drops WHERE id = ?", drop_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| StoreError::not_found("drop", drop_id))?;
        let earlier = read_proposals(&mut tx, drop_id).await?;
        // One that gave nothing can be read again.
        let is_empty = earlier.is_empty();
        if parse::<InboxState>(&before.state)? != InboxState::Unread && !is_empty {
            return Err(StoreError::Invalid("This was read already.".into()));
        }
        let mut all: Vec<String> = from_json("inbox_drops.notes", &before.notes)?;
        all.retain(|note| note != NOTHING_FOUND && !notes.contains(note));
        all.extend_from_slice(notes);
        let all = to_json("inbox_drops.notes", &all)?;
        let (now, state) = (now_ms(), InboxState::ToReview.as_str());
        sqlx::query!(
            "UPDATE inbox_drops SET state = ?, notes = ?, problem = NULL, updated_at = ? WHERE id = ?",
            state,
            all,
            now,
            drop_id
        )
        .execute(&mut *tx)
        .await?;
        for (place, draft) in (0_i64..).zip(drafts) {
            let id = new_id();
            let draft = to_json("inbox_proposals.draft", draft)?;
            sqlx::query!(
                "INSERT INTO inbox_proposals (id, drop_id, place, draft, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?)",
                id,
                drop_id,
                place,
                draft,
                now,
                now
            )
            .execute(&mut *tx)
            .await?;
        }
        settle(&mut tx, drop_id).await?;
        tx.commit().await?;
        Ok(())
    }

    /// The proposals of a drop, in the order of the material.
    pub async fn list_proposals(&self, drop_id: &str) -> StoreResult<Vec<Proposal>> {
        let mut connection = self.pool.acquire().await?;
        read_proposals(&mut connection, drop_id).await
    }

    /// One proposal.
    pub async fn get_proposal(&self, id: &str) -> StoreResult<Proposal> {
        let row = sqlx::query_as!(
            ProposalRow,
            "SELECT id, drop_id, state, draft, created_at, updated_at FROM inbox_proposals
             WHERE id = ?",
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("proposal", id))?;
        row.into_proposal()
    }

    /// Accepts or rejects a proposal, or opens it again. One that is applied stays so. When nothing of the drop
    /// waits any more, its material is deleted.
    pub async fn decide_proposal(&self, id: &str, state: ProposalState) -> StoreResult<()> {
        if state == ProposalState::Applied {
            let why = "A proposal is only applied together with the others.";
            return Err(StoreError::Invalid(why.into()));
        }
        let drop_id = self.get_proposal(id).await?.drop_id;
        let (state, now) = (state.as_str(), now_ms());
        let mut tx = self.begin_write().await?;
        let done = sqlx::query!(
            "UPDATE inbox_proposals SET state = ?, updated_at = ? WHERE id = ? AND state != 'applied'",
            state,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() > 0 {
            settle(&mut tx, &drop_id).await?;
            tx.commit().await?;
            return Ok(());
        }
        drop(tx);
        self.require_changed(id, 0).await
    }

    /// Keeps what the user made of a proposal. One that is applied stays as it is.
    pub async fn edit_proposal(&self, id: &str, draft: &ProposalDraft) -> StoreResult<()> {
        let (draft, now) = (to_json("inbox_proposals.draft", draft)?, now_ms());
        let done = sqlx::query!(
            "UPDATE inbox_proposals SET draft = ?, updated_at = ? WHERE id = ? AND state != 'applied'",
            draft,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        self.require_changed(id, done.rows_affected()).await
    }

    /// Says why no proposal was changed, when that is so.
    async fn require_changed(&self, id: &str, rows: u64) -> StoreResult<()> {
        if rows == 0 {
            self.get_proposal(id).await?;
            let why = "This proposal is applied already.";
            return Err(StoreError::Invalid(why.into()));
        }
        Ok(())
    }

    /// Deletes a drop with its material and its proposals. What was applied stays.
    pub async fn delete_drop(&self, id: &str) -> StoreResult<()> {
        let done = sqlx::query!("DELETE FROM inbox_drops WHERE id = ?", id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("drop", id));
        }
        Ok(())
    }
}

/// Says whether something of a drop still waits for the user. When all of its proposals are decided, its material goes:
/// a picture would otherwise stay in every backup. When there was none, it stays, to be read again or deleted.
pub(crate) async fn settle(tx: &mut SqliteConnection, drop_id: &str) -> StoreResult<()> {
    let waiting = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM inbox_proposals
           WHERE drop_id = ? AND state IN ('open', 'accepted')"#,
        drop_id
    )
    .fetch_one(&mut *tx)
    .await?;
    let state = match waiting {
        0 => InboxState::Done,
        _ => InboxState::ToReview,
    };
    let (state, now) = (state.as_str(), now_ms());
    sqlx::query!(
        "UPDATE inbox_drops SET state = ?, updated_at = ? WHERE id = ?",
        state,
        now,
        drop_id
    )
    .execute(&mut *tx)
    .await?;
    if waiting == 0 {
        sqlx::query!(
            "DELETE FROM inbox_material WHERE drop_id = ?1
             AND EXISTS (SELECT 1 FROM inbox_proposals WHERE drop_id = ?1)",
            drop_id
        )
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// See [`Store::list_proposals`].
pub(crate) async fn read_proposals(
    connection: &mut SqliteConnection,
    drop_id: &str,
) -> StoreResult<Vec<Proposal>> {
    let rows = sqlx::query_as!(
        ProposalRow,
        "SELECT id, drop_id, state, draft, created_at, updated_at FROM inbox_proposals
         WHERE drop_id = ? ORDER BY place",
        drop_id
    )
    .fetch_all(connection)
    .await?;
    rows.into_iter().map(ProposalRow::into_proposal).collect()
}

#[cfg(test)]
mod tests {
    use lodestone_domain::{Addition, Confidence, ItemBody};

    use super::*;
    use crate::test_util::temp_store;

    fn notes() -> NewDrop {
        NewDrop {
            kind: InboxKind::Dropped,
            name: "Notes from Thursday".into(),
            material: vec![
                Material {
                    name: "Pasted text".into(),
                    content: MaterialContent::Text("All money is in minor units. ü".into()),
                },
                Material {
                    name: "chat.png".into(),
                    content: MaterialContent::File {
                        media_type: "image/png".into(),
                        bytes: vec![0x89, 0, 255],
                    },
                },
            ],
            notes: vec!["a.zip was left out.".into()],
        }
    }

    fn draft(title: &str) -> ProposalDraft {
        ProposalDraft {
            title: title.into(),
            adds: Addition::Item {
                body: ItemBody::Template {
                    text: "x".to_owned(),
                },
                projects: None,
            },
            edits: vec![],
            removes: vec![],
            excerpt: "All money is in minor units.".into(),
            place: "Pasted text".into(),
            is_quoted: true,
            confidence: Confidence::High,
            question: String::new(),
            overlap: None,
        }
    }

    #[tokio::test]
    async fn a_drop_is_kept_until_somebody_deletes_it() {
        let (store, _dir) = temp_store().await;
        let ws = store.create_workspace("Acme", "").await.unwrap().id;
        let new = notes();
        let first = store.add_drop(&ws, &new).await.unwrap();
        assert_eq!(
            (first.name.as_str(), first.state),
            ("Notes from Thursday", InboxState::Unread)
        );
        assert_eq!(first.notes, new.notes);
        assert_eq!(store.drop_material(&first.id).await.unwrap(), new.material);

        let long = NewDrop {
            name: "ü".repeat(500),
            ..notes()
        };
        let second = store.add_drop(&ws, &long).await.unwrap();
        assert_eq!(second.name.chars().count(), MAX_NAME_CHARS);
        let ids: Vec<_> = store.list_drops(&ws).await.unwrap();
        let ids: Vec<_> = ids.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, [&second.id, &first.id]);

        store
            .set_drop_problem(&first.id, "No answer.")
            .await
            .unwrap();
        let failed = store.get_drop(&first.id).await.unwrap();
        assert_eq!(failed.problem.as_deref(), Some("No answer."));
        store.delete_drop(&first.id).await.unwrap();
        assert!(store.drop_material(&first.id).await.unwrap().is_empty());
        let gone = store.delete_drop(&first.id).await;
        assert!(matches!(gone, Err(StoreError::NotFound { .. })));

        let empty = NewDrop {
            material: vec![],
            ..notes()
        };
        let empty = store.add_drop(&ws, &empty).await;
        assert!(matches!(empty, Err(StoreError::Invalid(_))));
        store.delete_workspace(&ws).await.unwrap();
        assert!(store.list_drops(&ws).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_library_is_aligned_once_at_a_time() {
        let (store, _dir) = temp_store().await;
        let ws = store.create_workspace("Acme", "").await.unwrap().id;
        let empty = store.library_drop(&ws).await.unwrap_err();
        assert!(empty.to_string().contains("still empty"));
        let item = crate::ItemDraft {
            name: "Commit".into(),
            used_by: None,
            body: ItemBody::Template { text: "x".into() },
        };
        store.create_library_item(&ws, item).await.unwrap();
        store.add_drop(&ws, &notes()).await.unwrap();
        let first = store.library_drop(&ws).await.unwrap();
        assert_eq!(
            (first.kind, first.state),
            (InboxKind::Alignment, InboxState::Unread)
        );
        store
            .save_proposals(&first.id, &[draft("a")], &[])
            .await
            .unwrap();
        assert_eq!(store.library_drop(&ws).await.unwrap().id, first.id);
        let one = store.list_proposals(&first.id).await.unwrap().remove(0);
        let rejected = ProposalState::Rejected;
        store.decide_proposal(&one.id, rejected).await.unwrap();
        // What is done is history.
        assert_ne!(store.library_drop(&ws).await.unwrap().id, first.id);
        let kinds = store.list_drops(&ws).await.unwrap();
        let dropped = kinds.iter().filter(|d| d.kind == InboxKind::Dropped);
        assert_eq!((kinds.len(), dropped.count()), (3, 1));
        assert!(store.library_drop("gone").await.is_err());
    }

    #[tokio::test]
    async fn proposals_are_decided_one_by_one_or_together() {
        let (store, _dir) = temp_store().await;
        let ws = store.create_workspace("Acme", "").await.unwrap().id;
        let id = store.add_drop(&ws, &notes()).await.unwrap().id;
        store.set_drop_problem(&id, "No answer.").await.unwrap();
        let drafts = ["Money", "Migrations", "Invoices"].map(draft);
        let more = ["One was left out.".to_owned()];
        store.save_proposals(&id, &drafts, &more).await.unwrap();
        // A second answer, for example of a run that was thought lost, adds nothing.
        let twice = store.save_proposals(&id, &drafts, &[]).await;
        assert!(matches!(twice, Err(StoreError::Invalid(_))));

        let read = store.get_drop(&id).await.unwrap();
        assert_eq!((read.state, read.problem), (InboxState::ToReview, None));
        assert_eq!(read.notes.len(), 2);
        assert_eq!((read.proposals, read.open), (3, 3));
        let all = store.list_proposals(&id).await.unwrap();
        let kept: Vec<_> = all.iter().map(|p| p.draft.clone()).collect();
        assert_eq!(kept, drafts);

        let state = |at: usize, state| store.decide_proposal(&all[at].id, state);
        state(0, ProposalState::Rejected).await.unwrap();
        store.accept_open_proposals(&id).await.unwrap();
        state(2, ProposalState::Open).await.unwrap();
        let now = store.list_proposals(&id).await.unwrap();
        let states: Vec<_> = now.iter().map(|p| p.state).collect();
        use ProposalState::{Accepted, Applied, Open, Rejected};
        assert_eq!(states, [Rejected, Accepted, Open]);
        assert_eq!(store.get_drop(&id).await.unwrap().open, 1);

        store
            .edit_proposal(&all[1].id, &draft("Old migrations"))
            .await
            .unwrap();
        let edited = store.get_proposal(&all[1].id).await.unwrap();
        assert_eq!(edited.draft.title, "Old migrations");
        assert!(state(1, Applied).await.is_err());

        // What is applied stays as it is.
        sqlx::query("UPDATE inbox_proposals SET state = 'applied' WHERE id = ?")
            .bind(&all[1].id)
            .execute(&store.pool)
            .await
            .unwrap();
        let late = state(1, Rejected).await;
        assert!(matches!(late, Err(StoreError::Invalid(_))));
        let late = store.edit_proposal(&all[1].id, &draft("x")).await;
        assert!(matches!(late, Err(StoreError::Invalid(_))));
        let gone = store.decide_proposal("gone", Rejected).await;
        assert!(matches!(gone, Err(StoreError::NotFound { .. })));
    }
}

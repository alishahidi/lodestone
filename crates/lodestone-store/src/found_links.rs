//! Links that were found in the files of the projects, and what the user decided about them.

use lodestone_domain::{Confidence, FoundDraft, FoundLink, Id, LinkDraft, LinkKind, ProjectLink};
use sqlx::SqliteConnection;

use crate::links::{add_link, read_links};
use crate::rows::parse;
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

impl Store {
    /// Keeps what was found between the projects of a workspace. What the user decided about already stays
    /// decided, and an open suggestion that nothing speaks for any more goes, unless it is about one of the
    /// `unread` projects.
    pub async fn save_found_links(
        &self,
        workspace_id: &str,
        found: &[FoundDraft],
        unread: &[Id],
    ) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        for (id, draft) in read_open(&mut tx, workspace_id).await? {
            let is_same = |f: &FoundDraft| {
                (&f.from_id, &f.to_id, f.kind, &f.key)
                    == (&draft.from_id, &draft.to_id, draft.kind, &draft.key)
            };
            let is_unread = unread.contains(&draft.from_id) || unread.contains(&draft.to_id);
            if !is_unread && !found.iter().any(is_same) {
                sqlx::query!("DELETE FROM found_links WHERE id = ?", id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        for draft in found {
            let (id, kind, now) = (new_id(), draft.kind.as_str(), now_ms());
            let confidence = draft.confidence.as_str();
            // A project can be deleted while its files are read.
            sqlx::query!(
                "INSERT INTO found_links (id, from_id, to_id, kind, key, title, why, confidence, created_at)
                 SELECT ?, f.id, t.id, ?, ?, ?, ?, ?, ? FROM projects f JOIN projects t ON t.workspace_id = f.workspace_id
                 WHERE f.id = ? AND t.id = ? AND f.workspace_id = ?
                 ON CONFLICT (from_id, to_id, kind, key) DO UPDATE SET title = excluded.title, why = excluded.why,
                    confidence = excluded.confidence",
                id,
                kind,
                draft.key,
                draft.title,
                draft.why,
                confidence,
                now,
                draft.from_id,
                draft.to_id,
                workspace_id
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// The links that were found and that wait for the user, without those that the user has already.
    pub async fn list_found_links(&self, workspace_id: &str) -> StoreResult<Vec<FoundLink>> {
        let mut tx = self.pool.begin().await?;
        let links = read_links(&mut tx, workspace_id).await?;
        let is_new = |found: &FoundDraft| {
            !links
                .iter()
                .any(|l| found.is_covered_by(l.kind, &l.from_id, &l.to_id, &l.title))
        };
        let rows = sqlx::query!(
            "SELECT f.id, f.from_id, f.to_id, f.kind, f.key, f.title, f.why, f.confidence, f.created_at FROM found_links f
             JOIN projects p ON p.id = f.from_id WHERE p.workspace_id = ? AND f.state = 'open'
             ORDER BY f.created_at, f.rowid",
            workspace_id
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut open = vec![];
        for r in rows {
            let draft = FoundDraft {
                from_id: r.from_id,
                to_id: r.to_id,
                kind: parse::<LinkKind>(&r.kind)?,
                key: r.key,
                title: r.title,
                why: r.why,
                confidence: parse::<Confidence>(&r.confidence)?,
            };
            if is_new(&draft) {
                open.push(FoundLink {
                    id: r.id,
                    from_id: draft.from_id,
                    to_id: draft.to_id,
                    kind: draft.kind,
                    title: draft.title,
                    why: draft.why,
                    confidence: draft.confidence,
                    created_at: r.created_at,
                });
            }
        }
        Ok(open)
    }

    /// Makes a link of one that was found.
    pub async fn keep_found_link(&self, id: &str) -> StoreResult<ProjectLink> {
        let mut tx = self.begin_write().await?;
        decide(&mut tx, id, "kept").await?;
        let row = sqlx::query!(
            "SELECT from_id, to_id, kind, title FROM found_links WHERE id = ?",
            id
        )
        .fetch_one(&mut *tx)
        .await?;
        let draft = LinkDraft {
            from_id: row.from_id,
            to_id: row.to_id,
            kind: parse::<LinkKind>(&row.kind)?,
            title: row.title,
            note: String::new(),
            task_ids: vec![],
        };
        let link = add_link(&mut tx, draft).await?;
        tx.commit().await?;
        Ok(link)
    }

    /// The user does not want a link that was found. It is not suggested again.
    pub async fn dismiss_found_link(&self, id: &str) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        decide(&mut tx, id, "dismissed").await?;
        tx.commit().await?;
        Ok(())
    }
}

/// Decides about a suggestion, once.
async fn decide(tx: &mut SqliteConnection, id: &str, state: &str) -> StoreResult<()> {
    let done = sqlx::query!(
        "UPDATE found_links SET state = ? WHERE id = ? AND state = 'open'",
        state,
        id
    )
    .execute(tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(StoreError::not_found("suggestion", id));
    }
    Ok(())
}

async fn read_open(
    tx: &mut SqliteConnection,
    workspace_id: &str,
) -> StoreResult<Vec<(Id, FoundDraft)>> {
    let rows = sqlx::query!(
        "SELECT f.id, f.from_id, f.to_id, f.kind, f.key, f.title, f.why, f.confidence FROM found_links f
         JOIN projects p ON p.id = f.from_id WHERE p.workspace_id = ? AND f.state = 'open'",
        workspace_id
    )
    .fetch_all(tx)
    .await?;
    let open = rows.into_iter().map(|r| {
        let draft = FoundDraft {
            from_id: r.from_id,
            to_id: r.to_id,
            kind: parse::<LinkKind>(&r.kind)?,
            key: r.key,
            title: r.title,
            why: r.why,
            confidence: parse::<Confidence>(&r.confidence)?,
        };
        Ok((r.id, draft))
    });
    open.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::testing::Setup;

    fn found(s: &Setup, kind: LinkKind, key: &str, title: &str) -> FoundDraft {
        FoundDraft {
            from_id: s.billing.clone(),
            to_id: s.web.clone(),
            kind,
            key: key.into(),
            title: title.into(),
            why: format!("web-app uses {title}."),
            confidence: Confidence::Medium,
        }
    }

    async fn save(s: &Setup, found: &[FoundDraft]) {
        let saved = s.store.save_found_links(&s.workspace, found, &[]).await;
        saved.unwrap();
    }

    async fn titles(s: &Setup) -> Vec<String> {
        let open = s.store.list_found_links(&s.workspace).await.unwrap();
        open.into_iter().map(|f| f.title).collect()
    }

    #[tokio::test]
    async fn what_was_dismissed_or_kept_does_not_come_back() {
        let s = Setup::new().await;
        let money = found(&s, LinkKind::Library, "@acme/money", "@acme/money");
        let events = found(&s, LinkKind::Events, "", "invoice.paid");
        let rates = found(&s, LinkKind::Api, "rates", "Rates");
        let all = [money, events.clone(), rates];
        save(&s, &all).await;
        assert_eq!(titles(&s).await, ["@acme/money", "invoice.paid", "Rates"]);

        let open = s.store.list_found_links(&s.workspace).await.unwrap();
        s.store.dismiss_found_link(&open[0].id).await.unwrap();
        s.store.dismiss_found_link(&open[1].id).await.unwrap();
        let link = s.store.keep_found_link(&open[2].id).await.unwrap();
        assert_eq!((link.title.as_str(), link.kind), ("Rates", LinkKind::Api));
        assert_eq!(s.links().await, std::slice::from_ref(&link));
        assert!(titles(&s).await.is_empty());

        // Found again, one with another title, and also when it was gone in between.
        let more = FoundDraft {
            title: "invoice.paid, invoice.voided".into(),
            ..events
        };
        save(&s, &[]).await;
        save(&s, &[all[0].clone(), more, all[2].clone()]).await;
        assert!(titles(&s).await.is_empty());
        // The user who deletes a kept link does not want it.
        s.store.delete_link(&link.id).await.unwrap();
        save(&s, &all).await;
        assert!(titles(&s).await.is_empty());

        // A second click finds nothing to decide.
        for id in [&open[0].id, &open[2].id] {
            let again = s.store.keep_found_link(id).await.unwrap_err();
            assert!(matches!(again, StoreError::NotFound { .. }));
        }
        assert!(s.links().await.is_empty());
    }

    #[tokio::test]
    async fn a_suggestion_lives_as_long_as_the_files_speak_for_it() {
        let s = Setup::new().await;
        let money = found(&s, LinkKind::Library, "money", "money");
        let rates = found(&s, LinkKind::Api, "rates", "Rates");
        save(&s, &[money.clone(), rates.clone()]).await;
        let before = s.store.list_found_links(&s.workspace).await.unwrap();
        let renamed = FoundDraft {
            why: "Another file.".into(),
            confidence: Confidence::High,
            ..rates
        };
        save(&s, &[renamed]).await;
        let after = s.store.list_found_links(&s.workspace).await.unwrap();
        assert_eq!((after.len(), &after[0].id), (1, &before[1].id));
        assert_eq!(after[0].why, "Another file.");
        assert_eq!(
            (before[1].confidence, after[0].confidence),
            (Confidence::Medium, Confidence::High)
        );

        // Of a project whose folder was not there nobody knows.
        let unread = [s.web.clone()];
        let saved = s.store.save_found_links(&s.workspace, &[], &unread).await;
        saved.unwrap();
        assert_eq!(titles(&s).await, ["Rates"]);

        // A project that was deleted while it was read, and one of another workspace, leave nothing behind.
        let gone = FoundDraft {
            to_id: "gone".into(),
            ..money.clone()
        };
        let other = s.store.create_workspace("Other", "").await.unwrap().id;
        save(&s, &[gone]).await;
        s.store
            .save_found_links(&other, &[money], &[])
            .await
            .unwrap();
        assert!(titles(&s).await.is_empty());
        assert!(s.store.list_found_links(&other).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_link_that_the_user_has_is_not_suggested() {
        let s = Setup::new().await;
        let api = found(&s, LinkKind::Api, "invoices rest", "Invoices REST");
        save(
            &s,
            &[
                api,
                found(&s, LinkKind::Library, "invoices rest", "Invoices REST"),
            ],
        )
        .await;
        let link = s
            .store
            .create_link(s.draft("Our Invoices REST v2"))
            .await
            .unwrap();
        let open = s.store.list_found_links(&s.workspace).await.unwrap();
        assert_eq!((open.len(), open[0].kind), (1, LinkKind::Library));
        // It was not decided about, so it is there again without the link.
        s.store.delete_link(&link.id).await.unwrap();
        assert_eq!(titles(&s).await.len(), 2);
    }
}

//! What stands behind the links of the user, as the last look saw it.

use lodestone_domain::{LinkCall, LinkCalls, ProjectLink};

use crate::rows::{from_json, to_json};
use crate::{now_ms, Store, StoreResult};

impl Store {
    /// What stands behind each link of a workspace. A link that nobody looked at yet is not here.
    pub async fn list_link_calls(&self, workspace_id: &str) -> StoreResult<Vec<LinkCalls>> {
        let rows = sqlx::query!(
            "SELECT c.link_id, c.calls, c.looked_at FROM link_calls c JOIN project_links l ON l.id = c.link_id
             JOIN projects p ON p.id = l.from_id WHERE p.workspace_id = ? ORDER BY l.created_at, l.rowid",
            workspace_id
        )
        .fetch_all(&self.pool)
        .await?;
        // What cannot be read is as if nobody had looked: the next look writes it anew.
        let all = rows.into_iter().filter_map(|r| {
            Some(LinkCalls {
                calls: from_json::<Vec<LinkCall>>("calls", &r.calls).ok()?,
                link_id: r.link_id,
                looked_at: r.looked_at,
            })
        });
        Ok(all.collect())
    }

    /// Keeps what a look saw. A link can be deleted, or become one between other projects, while the files are read: then
    /// it says nothing about the link as it is now.
    pub async fn save_link_calls(&self, looked: &[(&ProjectLink, &[LinkCall])]) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        for (link, calls) in looked {
            let kind = link.kind.as_str();
            let calls = to_json("calls", calls)?;
            let now = now_ms();
            sqlx::query!(
                "INSERT INTO link_calls (link_id, calls, looked_at) SELECT id, ?, ? FROM project_links WHERE id = ? AND from_id = ? AND to_id = ? AND kind = ?
                 ON CONFLICT (link_id) DO UPDATE SET calls = excluded.calls, looked_at = excluded.looked_at",
                calls,
                now,
                link.id,
                link.from_id,
                link.to_id,
                kind
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use lodestone_domain::walk::FitState;

    use super::*;
    use crate::links::testing::Setup;

    #[tokio::test]
    async fn the_uses_of_a_link_live_as_long_as_the_link() {
        let s = Setup::new().await;
        let link = s.store.create_link(s.draft("Invoices")).await.unwrap();
        let call = LinkCall {
            name: "/invoices".into(),
            place: "src/api.ts:12".into(),
            there: Some("src/Invoices.java:4".into()),
            state: FitState::Has,
            words: "billing-api has /invoices.".into(),
        };
        let calls = vec![call.clone()];
        let mut gone = link.clone();
        gone.id = "gone".into();
        let looked = [(&link, calls.as_slice()), (&gone, calls.as_slice())];
        s.store.save_link_calls(&looked).await.unwrap();
        s.store.save_link_calls(&looked).await.unwrap();
        let all = s.store.list_link_calls(&s.workspace).await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!((&all[0].link_id, &all[0].calls), (&link.id, &vec![call]));
        // Another title changes nothing. Another direction is another link, and nothing is known about it.
        let mut draft = s.draft("Invoices v2");
        s.store.update_link(&link.id, draft.clone()).await.unwrap();
        assert_eq!(
            s.store.list_link_calls(&s.workspace).await.unwrap().len(),
            1
        );
        std::mem::swap(&mut draft.from_id, &mut draft.to_id);
        s.store.update_link(&link.id, draft).await.unwrap();
        let nothing = s.store.list_link_calls(&s.workspace).await.unwrap();
        assert!(nothing.is_empty());
        // A look that began before that comes too late.
        s.store.save_link_calls(&looked).await.unwrap();
        let nothing = s.store.list_link_calls(&s.workspace).await.unwrap();
        assert!(nothing.is_empty());
        s.store.delete_link(&link.id).await.unwrap();
        assert!(s
            .store
            .list_link_calls(&s.workspace)
            .await
            .unwrap()
            .is_empty());
    }
}

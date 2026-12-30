//! What stands behind the links of the user, as the last look saw it.

use lodestone_domain::{Id, LinkCall, LinkCalls};

use crate::{now_ms, Store, StoreError, StoreResult};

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
                calls: serde_json::from_str::<Vec<LinkCall>>(&r.calls).ok()?,
                link_id: r.link_id,
                looked_at: r.looked_at,
            })
        });
        Ok(all.collect())
    }

    /// Keeps what a look saw. A link can be deleted, or become one between other projects, while the files are read.
    pub async fn save_link_calls(&self, looked: &[(Id, Vec<LinkCall>)]) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        for (id, calls) in looked {
            let calls = serde_json::to_string(calls)
                .map_err(|e| StoreError::Invalid(format!("The uses of a link: {e}")))?;
            let now = now_ms();
            sqlx::query!(
                "INSERT INTO link_calls (link_id, calls, looked_at) SELECT id, ?, ? FROM project_links WHERE id = ?
                 ON CONFLICT (link_id) DO UPDATE SET calls = excluded.calls, looked_at = excluded.looked_at",
                calls,
                now,
                id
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
        let looked = [
            (link.id.clone(), vec![call.clone()]),
            ("gone".to_owned(), vec![call.clone()]),
        ];
        s.store.save_link_calls(&looked).await.unwrap();
        s.store.save_link_calls(&looked).await.unwrap();
        let all = s.store.list_link_calls(&s.workspace).await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!((&all[0].link_id, &all[0].calls), (&link.id, &vec![call]));
        s.store.delete_link(&link.id).await.unwrap();
        assert!(s.store.list_link_calls(&s.workspace).await.unwrap().is_empty());
    }
}

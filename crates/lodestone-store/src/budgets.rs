//! Budget repository. At most one limit per scope (and scope id).

use lodestone_domain::{Budget, BudgetRules, BudgetScope};

use crate::rows::parse;
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

/// The app setting that holds the [`BudgetRules`].
const RULES_KEY: &str = "budget_rules";

/// The highest limit. Far more than anyone uses, and exact in the user interface.
const MAX_LIMIT: i64 = 1_000_000_000_000;

struct BudgetRow {
    id: String,
    scope: String,
    scope_id: Option<String>,
    limit_tokens: i64,
    created_at: i64,
    updated_at: i64,
}

impl TryFrom<BudgetRow> for Budget {
    type Error = StoreError;

    fn try_from(r: BudgetRow) -> StoreResult<Self> {
        Ok(Budget {
            id: r.id,
            scope: parse(&r.scope)?,
            scope_id: r.scope_id,
            limit_tokens: r.limit_tokens,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

impl Store {
    /// Sets a limit in tokens, or takes it away with `None`. `scope_id` is the workspace, or the
    /// project, also for the limit of each of its tasks. The daily limit has none.
    pub async fn set_limit(
        &self,
        scope: BudgetScope,
        scope_id: Option<&str>,
        tokens: Option<i64>,
    ) -> StoreResult<()> {
        // The place must exist: nothing would ever delete a limit for one that does not.
        match (scope, scope_id) {
            (BudgetScope::Daily, None) => {}
            (BudgetScope::Workspace, Some(id)) => drop(self.get_workspace(id).await?),
            (BudgetScope::Project | BudgetScope::Task, Some(id)) => {
                drop(self.get_project(id).await?);
            }
            _ => {
                let why = "The daily limit has no scope id; every other limit needs one.";
                return Err(StoreError::Invalid(why.into()));
            }
        }
        let name = scope.as_str();
        let Some(tokens) = tokens else {
            let key = scope_id.unwrap_or_default();
            sqlx::query!(
                "DELETE FROM budgets WHERE scope = ? AND COALESCE(scope_id, '') = ?",
                name,
                key
            )
            .execute(&self.pool)
            .await?;
            return Ok(());
        };
        if !(1..=MAX_LIMIT).contains(&tokens) {
            let why = "A limit must be above zero, and at most a million million tokens.";
            return Err(StoreError::Invalid(why.into()));
        }
        let (id, now) = (new_id(), now_ms());
        sqlx::query!(
            "INSERT INTO budgets (id, scope, scope_id, limit_tokens, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (scope, COALESCE(scope_id, '')) DO UPDATE SET
                limit_tokens = excluded.limit_tokens, updated_at = excluded.updated_at",
            id,
            name,
            scope_id,
            tokens,
            now,
            now
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Every limit that is set.
    pub async fn list_budgets(&self) -> StoreResult<Vec<Budget>> {
        let rows = sqlx::query_as!(
            BudgetRow,
            "SELECT id, scope, scope_id, limit_tokens, created_at, updated_at
             FROM budgets ORDER BY scope, scope_id"
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Budget::try_from).collect()
    }

    /// What happens near a limit.
    pub async fn budget_rules(&self) -> StoreResult<BudgetRules> {
        Ok(self.get_setting(RULES_KEY).await?.unwrap_or_default())
    }

    /// Changes what happens near a limit.
    pub async fn set_budget_rules(&self, rules: &BudgetRules) -> StoreResult<()> {
        rules.validate().map_err(StoreError::Invalid)?;
        self.set_setting(RULES_KEY, rules).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;

    #[tokio::test]
    async fn a_limit_is_set_changed_and_taken_away() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let daily = BudgetScope::Daily;
        store.set_limit(daily, None, Some(1000)).await.unwrap();
        store.set_limit(daily, None, Some(2000)).await.unwrap();
        for scope in [BudgetScope::Project, BudgetScope::Task] {
            let set = store.set_limit(scope, Some(&p.id), Some(5));
            set.await.unwrap();
        }
        let all = store.list_budgets().await.unwrap();
        let found: Vec<_> = all.iter().map(|b| (b.scope, b.limit_tokens)).collect();
        let expected = [
            (daily, 2000),
            (BudgetScope::Project, 5),
            (BudgetScope::Task, 5),
        ];
        assert_eq!(found, expected);

        store.set_limit(daily, None, None).await.unwrap();
        assert_eq!(store.list_budgets().await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_limit_that_makes_no_sense_is_refused() {
        let (store, _dir) = temp_store().await;
        let (daily, project) = (BudgetScope::Daily, BudgetScope::Project);
        for tokens in [0, -5, MAX_LIMIT + 1] {
            let set = store.set_limit(daily, None, Some(tokens)).await;
            assert!(matches!(set, Err(StoreError::Invalid(_))), "{tokens}");
        }
        for (scope, id) in [(daily, Some("p")), (project, None)] {
            let set = store.set_limit(scope, id, Some(5)).await;
            assert!(matches!(set, Err(StoreError::Invalid(_))));
        }
        let gone = store.set_limit(project, Some("gone"), Some(5)).await;
        assert!(matches!(gone, Err(StoreError::NotFound { .. })));
        assert_eq!(store.list_budgets().await.unwrap(), []);
    }

    #[tokio::test]
    async fn rules_are_kept_when_they_make_sense() {
        let (store, _dir) = temp_store().await;
        assert_eq!(store.budget_rules().await.unwrap(), BudgetRules::default());
        let mut rules = BudgetRules {
            warn_pct: 50,
            step_down: false,
            ..Default::default()
        };
        store.set_budget_rules(&rules).await.unwrap();
        assert_eq!(store.budget_rules().await.unwrap(), rules);
        rules.warn_pct = 95;
        assert!(store.set_budget_rules(&rules).await.is_err());
        assert_eq!(store.budget_rules().await.unwrap().warn_pct, 50);
    }
}

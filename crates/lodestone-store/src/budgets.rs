//! Budget repository. One budget per scope (and scope id).

use lodestone_domain::{Budget, BudgetScope};

use crate::rows::parse;
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

struct BudgetRow {
    id: String,
    scope: String,
    scope_id: Option<String>,
    limit_tokens: i64,
    limit_usd: Option<f64>,
    warn_pct: i64,
    pause_pct: i64,
    stop_pct: i64,
    created_at: i64,
    updated_at: i64,
}

fn pct(v: i64) -> u8 {
    u8::try_from(v.clamp(0, 255)).unwrap_or(u8::MAX)
}

impl TryFrom<BudgetRow> for Budget {
    type Error = StoreError;

    fn try_from(r: BudgetRow) -> StoreResult<Self> {
        Ok(Budget {
            id: r.id,
            scope: parse(&r.scope)?,
            scope_id: r.scope_id,
            limit_tokens: r.limit_tokens,
            limit_usd: r.limit_usd,
            warn_pct: pct(r.warn_pct),
            pause_pct: pct(r.pause_pct),
            stop_pct: pct(r.stop_pct),
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

/// Checks budget fields before saving.
fn validate(b: &Budget) -> StoreResult<()> {
    if b.limit_tokens <= 0 {
        return Err(StoreError::Invalid(
            "A budget limit must be above zero.".into(),
        ));
    }
    if !(b.warn_pct <= b.pause_pct && b.pause_pct <= b.stop_pct) {
        return Err(StoreError::Invalid(
            "Thresholds must satisfy warn ≤ pause ≤ stop.".into(),
        ));
    }
    if (b.scope == BudgetScope::Daily) != b.scope_id.is_none() {
        return Err(StoreError::Invalid(
            "Daily budgets have no scope id; every other scope needs one.".into(),
        ));
    }
    Ok(())
}

impl Store {
    /// Creates or replaces the budget for `budget.scope` / `budget.scope_id`.
    /// `id`, `created_at` and `updated_at` of the input are ignored.
    pub async fn upsert_budget(&self, budget: &Budget) -> StoreResult<Budget> {
        validate(budget)?;
        let now = now_ms();
        let id = new_id();
        let scope = budget.scope.as_str();
        let warn = i64::from(budget.warn_pct);
        let pause = i64::from(budget.pause_pct);
        let stop = i64::from(budget.stop_pct);
        sqlx::query!(
            "INSERT INTO budgets (id, scope, scope_id, limit_tokens, limit_usd, warn_pct, pause_pct, stop_pct, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (scope, COALESCE(scope_id, '')) DO UPDATE SET
                limit_tokens = excluded.limit_tokens, limit_usd = excluded.limit_usd,
                warn_pct = excluded.warn_pct, pause_pct = excluded.pause_pct,
                stop_pct = excluded.stop_pct, updated_at = excluded.updated_at",
            id,
            scope,
            budget.scope_id,
            budget.limit_tokens,
            budget.limit_usd,
            warn,
            pause,
            stop,
            now,
            now
        )
        .execute(&self.pool)
        .await?;
        self.get_budget(budget.scope, budget.scope_id.as_deref())
            .await?
            .ok_or_else(|| StoreError::not_found("budget", scope))
    }

    /// The budget for a scope, if one is set.
    pub async fn get_budget(
        &self,
        scope: BudgetScope,
        scope_id: Option<&str>,
    ) -> StoreResult<Option<Budget>> {
        let scope = scope.as_str();
        let key = scope_id.unwrap_or("");
        let row = sqlx::query_as!(
            BudgetRow,
            "SELECT id, scope, scope_id, limit_tokens, limit_usd, warn_pct, pause_pct, stop_pct, created_at, updated_at
             FROM budgets WHERE scope = ? AND COALESCE(scope_id, '') = ?",
            scope,
            key
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(Budget::try_from).transpose()
    }

    /// Every budget.
    pub async fn list_budgets(&self) -> StoreResult<Vec<Budget>> {
        let rows = sqlx::query_as!(
            BudgetRow,
            "SELECT id, scope, scope_id, limit_tokens, limit_usd, warn_pct, pause_pct, stop_pct, created_at, updated_at
             FROM budgets ORDER BY scope, scope_id"
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Budget::try_from).collect()
    }

    /// Removes the budget for a scope.
    pub async fn delete_budget(
        &self,
        scope: BudgetScope,
        scope_id: Option<&str>,
    ) -> StoreResult<()> {
        let scope = scope.as_str();
        let key = scope_id.unwrap_or("");
        sqlx::query!(
            "DELETE FROM budgets WHERE scope = ? AND COALESCE(scope_id, '') = ?",
            scope,
            key
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_util::temp_store;

    pub(crate) fn budget(scope: BudgetScope, scope_id: Option<&str>, limit: i64) -> Budget {
        Budget {
            id: String::new(),
            scope,
            scope_id: scope_id.map(Into::into),
            limit_tokens: limit,
            limit_usd: None,
            warn_pct: 70,
            pause_pct: 90,
            stop_pct: 100,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[tokio::test]
    async fn upsert_replaces_same_scope() {
        let (store, _dir) = temp_store().await;
        let a = store
            .upsert_budget(&budget(BudgetScope::Daily, None, 1000))
            .await
            .unwrap();
        let b = store
            .upsert_budget(&budget(BudgetScope::Daily, None, 2000))
            .await
            .unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(b.limit_tokens, 2000);
        store
            .upsert_budget(&budget(BudgetScope::Project, Some("p1"), 5))
            .await
            .unwrap();
        assert_eq!(store.list_budgets().await.unwrap().len(), 2);
        store.delete_budget(BudgetScope::Daily, None).await.unwrap();
        assert!(store
            .get_budget(BudgetScope::Daily, None)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn invalid_budgets_rejected() {
        let (store, _dir) = temp_store().await;
        let mut b = budget(BudgetScope::Project, Some("p"), 10);
        b.warn_pct = 95;
        assert!(matches!(
            store.upsert_budget(&b).await,
            Err(StoreError::Invalid(_))
        ));
        assert!(store
            .upsert_budget(&budget(BudgetScope::Project, None, 10))
            .await
            .is_err());
        assert!(store
            .upsert_budget(&budget(BudgetScope::Daily, None, 0))
            .await
            .is_err());
    }
}

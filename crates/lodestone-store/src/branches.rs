//! What is known about the branches of a project besides what git says.

use lodestone_domain::conflicts::MergeDraft;
use lodestone_domain::{BranchChoice, Finish, ProjectBranch, PullState};
use sqlx::SqliteConnection;

use crate::rows::{from_json, parse, to_json};
use crate::{now_ms, Store, StoreResult};

/// Notes the branch that somebody chose. Where it started and whose it is stays as it was noted first,
/// and so does what happens at its end when work only goes on there.
pub(crate) async fn note_branch(
    conn: &mut SqliteConnection,
    project_id: &str,
    choice: &BranchChoice,
) -> StoreResult<()> {
    let now = now_ms();
    let finish = choice.finish.as_str();
    let is_users = !choice.is_new;
    sqlx::query!(
        "INSERT INTO project_branches (project_id, name, base, finish, is_users, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (project_id, name) DO UPDATE SET finish = CASE WHEN excluded.is_users THEN finish ELSE excluded.finish END, updated_at = excluded.updated_at",
        project_id,
        choice.name,
        choice.base,
        finish,
        is_users,
        now,
        now
    )
    .execute(conn)
    .await?;
    Ok(())
}

impl Store {
    /// Notes a branch that the user made or chose.
    pub async fn note_branch(&self, project_id: &str, choice: &BranchChoice) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        note_branch(&mut tx, project_id, choice).await?;
        tx.commit().await?;
        Ok(())
    }

    /// The branches of a project that something is known about.
    pub async fn known_branches(&self, project_id: &str) -> StoreResult<Vec<ProjectBranch>> {
        let rows = sqlx::query!(
            r#"SELECT name, base, finish, is_users AS "is_users: bool", pr_url, pr_state
               FROM project_branches WHERE project_id = ? ORDER BY name"#,
            project_id
        );
        let rows = rows.fetch_all(&self.pool).await?.into_iter();
        rows.map(|r| {
            Ok(ProjectBranch {
                name: r.name,
                base: r.base,
                finish: parse(&r.finish)?,
                is_users: r.is_users,
                pr_url: r.pr_url,
                pr_state: r.pr_state.as_deref().map(parse).transpose()?,
            })
        })
        .collect()
    }

    /// Notes where the user wants the work of a branch to go.
    pub async fn choose_target(
        &self,
        project_id: &str,
        name: &str,
        target: &str,
    ) -> StoreResult<()> {
        let now = now_ms();
        let finish = Finish::PullRequest.as_str();
        sqlx::query!(
            "INSERT INTO project_branches (project_id, name, base, finish, is_users, target, target_at, created_at, updated_at)
             VALUES (?, ?, ?, ?, 1, ?, ?, ?, ?)
             ON CONFLICT (project_id, name) DO UPDATE SET target = excluded.target, target_at = excluded.target_at, updated_at = excluded.updated_at",
            project_id,
            name,
            target,
            finish,
            target,
            now,
            now,
            now
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The branches whose target the user chose, each with it, the newest choice first.
    pub async fn chosen_targets(&self, project_id: &str) -> StoreResult<Vec<(String, String)>> {
        let rows = sqlx::query!(
            r#"SELECT name, target AS "target!" FROM project_branches
               WHERE project_id = ? AND target IS NOT NULL ORDER BY target_at DESC"#,
            project_id
        );
        let rows = rows.fetch_all(&self.pool).await?.into_iter();
        Ok(rows.map(|r| (r.name, r.target)).collect())
    }

    /// Notes the pull request of a branch, and how it is.
    pub async fn note_pull_request(
        &self,
        project_id: &str,
        name: &str,
        url: &str,
        state: PullState,
    ) -> StoreResult<()> {
        let (state, now) = (state.as_str(), now_ms());
        sqlx::query!(
            "UPDATE project_branches SET pr_url = ?, pr_state = ?, updated_at = ? WHERE project_id = ? AND name = ?",
            url,
            state,
            now,
            project_id,
            name
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Forgets a branch that is gone.
    pub async fn forget_branch(&self, project_id: &str, name: &str) -> StoreResult<()> {
        sqlx::query!(
            "DELETE FROM project_branches WHERE project_id = ? AND name = ?",
            project_id,
            name
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The merge of a project that waits for the user's decisions.
    pub async fn merge_draft(&self, project_id: &str) -> StoreResult<Option<MergeDraft>> {
        let draft = sqlx::query_scalar!(
            "SELECT draft FROM merge_drafts WHERE project_id = ?",
            project_id
        );
        let draft = draft.fetch_optional(&self.pool).await?;
        draft
            .map(|json| from_json("merge_drafts.draft", &json))
            .transpose()
    }

    /// Keeps such a merge, or what was decided about it since. `None` forgets it.
    pub async fn keep_merge_draft(
        &self,
        project_id: &str,
        draft: Option<&MergeDraft>,
    ) -> StoreResult<()> {
        let Some(draft) = draft else {
            sqlx::query!("DELETE FROM merge_drafts WHERE project_id = ?", project_id)
                .execute(&self.pool)
                .await?;
            return Ok(());
        };
        let (json, now) = (to_json("merge_drafts.draft", draft)?, now_ms());
        sqlx::query!(
            "INSERT INTO merge_drafts (project_id, draft, updated_at) VALUES (?, ?, ?)
             ON CONFLICT (project_id) DO UPDATE SET draft = excluded.draft, updated_at = excluded.updated_at",
            project_id,
            json,
            now
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

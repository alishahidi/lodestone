//! Skill library and per-project installs.

use lodestone_domain::{ProjectSkill, Skill, SkillSource};
use serde_json::json;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::rows::{from_json, parse, to_json};
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

/// Input for registering (or refreshing) a skill.
#[derive(Debug, Clone)]
pub struct NewSkill {
    /// Name.
    pub name: String,
    /// Description.
    pub description: String,
    /// Tags.
    pub tags: Vec<String>,
    /// Source kind.
    pub source: SkillSource,
    /// Folder or git URL of the source.
    pub source_ref: String,
    /// Local folder of the skill.
    pub local_path: String,
    /// Version.
    pub version: String,
}

struct SkillRow {
    id: String,
    name: String,
    description: String,
    tags: String,
    source: String,
    source_ref: String,
    local_path: String,
    version: String,
    enabled: bool,
    created_at: i64,
    updated_at: i64,
}

impl TryFrom<SkillRow> for Skill {
    type Error = StoreError;

    fn try_from(r: SkillRow) -> StoreResult<Self> {
        Ok(Skill {
            id: r.id,
            name: r.name,
            description: r.description,
            tags: from_json("skills.tags", &r.tags)?,
            source: parse(&r.source)?,
            source_ref: r.source_ref,
            local_path: r.local_path,
            version: r.version,
            enabled: r.enabled,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

impl Store {
    /// Inserts a skill, or refreshes it when the same source already has a
    /// skill with that name. Keeps the `enabled` flag.
    pub async fn upsert_skill(&self, s: &NewSkill) -> StoreResult<Skill> {
        let id = new_id();
        let now = now_ms();
        let tags = to_json("skills.tags", &s.tags)?;
        let source = s.source.as_str();
        sqlx::query!(
            "INSERT INTO skills (id, name, description, tags, source, source_ref, local_path, version, enabled, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?)
             ON CONFLICT (source, source_ref, name) DO UPDATE SET
                description = excluded.description, tags = excluded.tags,
                local_path = excluded.local_path, version = excluded.version,
                updated_at = excluded.updated_at",
            id,
            s.name,
            s.description,
            tags,
            source,
            s.source_ref,
            s.local_path,
            s.version,
            now,
            now
        )
        .execute(&self.pool)
        .await?;
        let row = sqlx::query_as!(
            SkillRow,
            r#"SELECT id, name, description, tags, source, source_ref, local_path, version,
                enabled AS "enabled: bool", created_at, updated_at
               FROM skills WHERE source = ? AND source_ref = ? AND name = ?"#,
            source,
            s.source_ref,
            s.name
        )
        .fetch_one(&self.pool)
        .await?;
        row.try_into()
    }

    /// Every skill, by name.
    pub async fn list_skills(&self) -> StoreResult<Vec<Skill>> {
        let rows = sqlx::query_as!(
            SkillRow,
            r#"SELECT id, name, description, tags, source, source_ref, local_path, version,
                enabled AS "enabled: bool", created_at, updated_at
               FROM skills ORDER BY name COLLATE NOCASE, id"#
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Skill::try_from).collect()
    }

    /// Loads one skill.
    pub async fn get_skill(&self, id: &str) -> StoreResult<Skill> {
        let row = sqlx::query_as!(
            SkillRow,
            r#"SELECT id, name, description, tags, source, source_ref, local_path, version,
                enabled AS "enabled: bool", created_at, updated_at
               FROM skills WHERE id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("skill", id))?;
        row.try_into()
    }

    /// Enables or disables a skill for auto-install.
    pub async fn set_skill_enabled(&self, id: &str, enabled: bool) -> StoreResult<()> {
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE skills SET enabled = ?, updated_at = ? WHERE id = ?",
            enabled,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("skill", id));
        }
        Ok(())
    }

    /// Removes every skill of a source (when the user removes the source).
    pub async fn delete_skills_from_source(
        &self,
        source: SkillSource,
        source_ref: &str,
    ) -> StoreResult<u64> {
        let s = source.as_str();
        let done = sqlx::query!(
            "DELETE FROM skills WHERE source = ? AND source_ref = ?",
            s,
            source_ref
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }

    /// Records that a skill was installed into a project (idempotent).
    pub async fn record_project_skill(
        &self,
        project_id: &str,
        skill_id: &str,
        reason: &str,
        task_id: Option<&str>,
    ) -> StoreResult<ProjectSkill> {
        let id = new_id();
        let now = now_ms();
        let mut tx = self.begin_write().await?;
        let inserted = sqlx::query!(
            "INSERT OR IGNORE INTO project_skills (id, project_id, skill_id, installed_at, reason, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            id,
            project_id,
            skill_id,
            now,
            reason,
            now,
            now
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if inserted > 0 {
            insert_event(
                &mut tx,
                &NewEvent::new(
                    event_kinds::SKILL_INSTALLED,
                    Some(project_id),
                    task_id,
                    json!({ "skill_id": skill_id, "reason": reason }),
                ),
            )
            .await?;
        }
        let row = sqlx::query_as!(
            ProjectSkill,
            "SELECT id, project_id, skill_id, installed_at, reason, created_at, updated_at
             FROM project_skills WHERE project_id = ? AND skill_id = ?",
            project_id,
            skill_id
        )
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row)
    }

    /// Skills installed into a project.
    pub async fn list_project_skills(&self, project_id: &str) -> StoreResult<Vec<ProjectSkill>> {
        let rows = sqlx::query_as!(
            ProjectSkill,
            "SELECT id, project_id, skill_id, installed_at, reason, created_at, updated_at
             FROM project_skills WHERE project_id = ? ORDER BY installed_at, id",
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;

    fn skill(version: &str) -> NewSkill {
        NewSkill {
            name: "ui-design".into(),
            description: "Design rules".into(),
            tags: vec!["ui".into()],
            source: SkillSource::Builtin,
            source_ref: "builtin".into(),
            local_path: "/skills/ui-design".into(),
            version: version.into(),
        }
    }

    #[tokio::test]
    async fn upsert_keeps_identity_and_enabled() {
        let (store, _dir) = temp_store().await;
        let a = store.upsert_skill(&skill("1")).await.unwrap();
        store.set_skill_enabled(&a.id, false).await.unwrap();
        let b = store.upsert_skill(&skill("2")).await.unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(b.version, "2");
        assert!(!b.enabled);
        assert_eq!(b.tags, ["ui"]);
        assert_eq!(store.list_skills().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn install_is_idempotent() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let s = store.upsert_skill(&skill("1")).await.unwrap();
        let a = store
            .record_project_skill(&p.id, &s.id, "tag ui", None)
            .await
            .unwrap();
        let b = store
            .record_project_skill(&p.id, &s.id, "again", None)
            .await
            .unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(b.reason, "tag ui");
        assert_eq!(store.list_project_skills(&p.id).await.unwrap().len(), 1);
        let installs = store
            .list_project_events(&p.id, 10)
            .await
            .unwrap()
            .into_iter()
            .filter(|e| e.kind == event_kinds::SKILL_INSTALLED)
            .count();
        assert_eq!(installs, 1);
        assert_eq!(
            store
                .delete_skills_from_source(SkillSource::Builtin, "builtin")
                .await
                .unwrap(),
            1
        );
        assert!(store.list_project_skills(&p.id).await.unwrap().is_empty());
    }
}

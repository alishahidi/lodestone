//! Database backups: one a day (the last 7 are kept), and one before each update of the schema.

use std::path::{Path, PathBuf};

use sqlx::migrate::Migrator;

use crate::{Store, StoreError, StoreResult};

/// How many daily backups are kept.
pub const BACKUPS_KEPT: usize = 7;

const PREFIX: &str = "lodestone-";
const SUFFIX: &str = ".db";

/// Ending of a backup that is still being written.
const PARTIAL: &str = ".partial";

/// Writes `backup_dir/lodestone-<day>.db` unless today's backup exists, then
/// deletes the oldest backups beyond [`BACKUPS_KEPT`]. `day` is a sortable
/// date string such as `2026-12-21`. Returns the path when a backup was made.
pub async fn backup_daily(
    store: &Store,
    backup_dir: &Path,
    day: &str,
) -> StoreResult<Option<PathBuf>> {
    if day.is_empty() || !day.chars().all(|c| c.is_ascii_digit() || c == '-') {
        return Err(StoreError::Invalid(format!("bad backup day: {day:?}")));
    }
    std::fs::create_dir_all(backup_dir)?;
    let target = backup_dir.join(format!("{PREFIX}{day}{SUFFIX}"));
    let made = if target.exists() && is_complete(&target).await {
        None
    } else {
        write_backup(store, &target).await?;
        Some(target)
    };
    prune(backup_dir)?;
    Ok(made)
}

/// The newest migration that a database has had. `None` for a new, empty one.
pub(crate) async fn last_migration(store: &Store) -> StoreResult<Option<i64>> {
    let tables: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE name = '_sqlx_migrations'")
            .fetch_one(store.pool())
            .await?;
    if tables == 0 {
        return Ok(None);
    }
    let last = sqlx::query_scalar("SELECT COALESCE(MAX(version), 0) FROM _sqlx_migrations");
    Ok(Some(last.fetch_one(store.pool()).await?))
}

/// Copies an existing database that `migrations` is about to change to
/// `backup_dir/before-update-<its last migration>.db`.
pub(crate) async fn backup_before_update(
    store: &Store,
    migrations: &Migrator,
    backup_dir: &Path,
) -> StoreResult<()> {
    let Some(applied) = last_migration(store).await? else {
        return Ok(());
    };
    if migrations.iter().all(|m| m.version <= applied) {
        return Ok(());
    }
    std::fs::create_dir_all(backup_dir)?;
    write_backup(
        store,
        &backup_dir.join(format!("before-update-{applied}{SUFFIX}")),
    )
    .await
}

/// Writes a consistent copy of the database while the app runs (`VACUUM INTO`). The copy gets
/// its final name only when it is complete, so a kill or a full disk never leaves a broken backup.
async fn write_backup(store: &Store, target: &Path) -> StoreResult<()> {
    let mut partial = target.as_os_str().to_owned();
    partial.push(PARTIAL);
    let partial = PathBuf::from(partial);
    if partial.exists() {
        std::fs::remove_file(&partial)?;
    }
    sqlx::query("VACUUM INTO ?")
        .bind(partial.to_string_lossy().into_owned())
        .execute(store.pool())
        .await?;
    std::fs::rename(&partial, target)?;
    Ok(())
}

/// Whether a backup holds a database with tables. Older versions could leave a broken one.
async fn is_complete(backup: &Path) -> bool {
    match Store::open_read_only(backup).await {
        Ok(copy) => {
            let ok = copy.list_workspaces().await.is_ok();
            copy.close().await;
            ok
        }
        Err(_) => false,
    }
}

/// Deletes the oldest daily backups and what interrupted ones left behind.
fn prune(dir: &Path) -> StoreResult<()> {
    let mut backups = Vec::new();
    for path in std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
    {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name.starts_with(PREFIX) && name.ends_with(PARTIAL) {
            std::fs::remove_file(path)?;
        } else if name.starts_with(PREFIX) && name.ends_with(SUFFIX) {
            backups.push(path);
        }
    }
    backups.sort();
    let excess = backups.len().saturating_sub(BACKUPS_KEPT);
    for old in backups.into_iter().take(excess) {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::temp_store;

    #[tokio::test]
    async fn keeps_seven_and_skips_existing() {
        let (store, dir) = temp_store().await;
        let backups = dir.path().join("backups");
        for d in 1..=9 {
            let day = format!("2026-12-{d:02}");
            assert!(backup_daily(&store, &backups, &day)
                .await
                .unwrap()
                .is_some());
        }
        assert!(backup_daily(&store, &backups, "2026-12-09")
            .await
            .unwrap()
            .is_none());
        let mut names: Vec<_> = std::fs::read_dir(&backups)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names.len(), BACKUPS_KEPT);
        assert_eq!(names[0], "lodestone-2026-12-03.db");

        // A backup is a working database.
        let copy = Store::open_read_only(&backups.join("lodestone-2026-12-09.db"))
            .await
            .unwrap();
        assert!(copy.list_workspaces().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_interrupted_backup_is_made_again() {
        let (store, dir) = temp_store().await;
        store.create_workspace("Acme", "").await.unwrap();
        let backups = dir.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        // What a full disk or a kill leaves: under the final name (older versions) or the partial one.
        let target = backups.join("lodestone-2026-12-22.db");
        std::fs::write(&target, b"").unwrap();
        std::fs::write(backups.join("lodestone-2026-12-21.db.partial"), b"half").unwrap();

        let made = backup_daily(&store, &backups, "2026-12-22").await.unwrap();
        assert_eq!(made.as_deref(), Some(target.as_path()));
        let restored = Store::open(&target).await.unwrap();
        assert_eq!(restored.list_workspaces().await.unwrap()[0].name, "Acme");
        restored.close().await;
        assert!(!backups.join("lodestone-2026-12-21.db.partial").exists());
    }

    #[tokio::test]
    async fn an_update_backs_up_the_old_database_first() {
        let (store, dir) = temp_store().await;
        store.create_workspace("Acme", "").await.unwrap();
        // An older database: its last migration has not run yet.
        sqlx::query("DELETE FROM _sqlx_migrations")
            .execute(store.pool())
            .await
            .unwrap();
        store.close().await;

        // The migration then fails, because its tables exist. The backup must be there anyway.
        let backups = dir.path().join("backups");
        let path = dir.path().join(crate::DB_FILE_NAME);
        assert!(Store::open_with_backup(&path, &backups).await.is_err());
        let copy = Store::open_read_only(&backups.join("before-update-0.db"))
            .await
            .unwrap();
        assert_eq!(copy.list_workspaces().await.unwrap()[0].name, "Acme");
    }

    #[tokio::test]
    async fn an_update_keeps_the_data_and_the_old_database() {
        let dir = tempfile::tempdir().unwrap();
        let (path, backups) = (dir.path().join("l.db"), dir.path().join("backups"));
        // As the version before the last migration left it.
        let mut known: Vec<_> = crate::MIGRATIONS.iter().cloned().collect();
        let newest = known.pop().unwrap().version;
        let before = known.last().unwrap().version;
        let older = Migrator {
            migrations: known.into(),
            ..Migrator::DEFAULT
        };
        let store = Store::connect(&path).await.unwrap();
        older.run(store.pool()).await.unwrap();
        store.create_workspace("Acme", "").await.unwrap();
        store.close().await;

        let store = Store::open_with_backup(&path, &backups).await.unwrap();
        assert_eq!(last_migration(&store).await.unwrap(), Some(newest));
        assert_eq!(store.list_workspaces().await.unwrap()[0].name, "Acme");
        let copy = backups.join(format!("before-update-{before}.db"));
        let copy = Store::open_read_only(&copy).await.unwrap();
        assert_eq!(last_migration(&copy).await.unwrap(), Some(before));
        assert_eq!(copy.list_workspaces().await.unwrap()[0].name, "Acme");
    }

    #[tokio::test]
    async fn a_new_or_current_database_needs_no_update_backup() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        for _ in 0..2 {
            let store = Store::open_with_backup(&dir.path().join("l.db"), &backups)
                .await
                .unwrap();
            store.close().await;
        }
        assert!(!backups.exists());
    }

    #[tokio::test]
    async fn rejects_odd_day_strings() {
        let (store, dir) = temp_store().await;
        assert!(backup_daily(&store, dir.path(), "../x").await.is_err());
    }
}

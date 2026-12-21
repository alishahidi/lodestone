//! Daily database backups (keep the last 7).

use std::path::{Path, PathBuf};

use crate::{Store, StoreError, StoreResult};

/// How many daily backups are kept.
pub const BACKUPS_KEPT: usize = 7;

const PREFIX: &str = "lodestone-";
const SUFFIX: &str = ".db";

/// Writes `backup_dir/lodestone-<day>.db` unless today's backup exists, then
/// deletes the oldest backups beyond [`BACKUPS_KEPT`]. `day` is a sortable
/// date string such as `2026-12-21`. Returns the path when a backup was made.
///
/// Uses `VACUUM INTO`, which produces a consistent copy while the app runs.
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
    let made = if target.exists() {
        None
    } else {
        let target_str = target.to_string_lossy().into_owned();
        sqlx::query("VACUUM INTO ?")
            .bind(&target_str)
            .execute(store.pool())
            .await?;
        Some(target)
    };
    prune(backup_dir)?;
    Ok(made)
}

fn prune(dir: &Path) -> StoreResult<()> {
    let mut backups: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(SUFFIX))
        })
        .collect();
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
    async fn rejects_odd_day_strings() {
        let (store, dir) = temp_store().await;
        assert!(backup_daily(&store, dir.path(), "../x").await.is_err());
    }
}

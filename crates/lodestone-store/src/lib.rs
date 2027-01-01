//! SQLite persistence for Lodestone: migrations, repositories and the append-only event log.
//!
//! [`Store`] wraps a connection pool. Repository methods are grouped by
//! entity in submodules (`impl Store` blocks). All queries are checked at
//! compile time by `sqlx` (offline data lives in `.sqlx/`).

mod approval;
mod attached;
mod backup;
mod branches;
mod budgets;
mod change_approval;
mod change_checks;
mod change_reviews;
mod change_runs;
mod change_sets;
mod checkpoints;
mod decisions;
mod documents;
mod error;
mod events;
mod found_links;
mod inbox;
mod inbox_apply;
mod library;
mod library_files;
mod library_sources;
mod link_calls;
mod links;
mod messages;
mod milestones;
mod permissions;
mod plan_drafts;
mod project_messages;
mod projects;
mod purposes;
mod requests;
mod research;
mod resumes;
mod returns;
mod rows;
mod runs;
mod sessions;
mod settings;
mod spent;
mod standing_still;
mod tasks;
mod walks;
mod workspace_runs;
mod workspaces;

use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Sqlite, SqlitePool, Transaction};

pub use backup::{backup_daily, BACKUPS_KEPT};
pub use change_reviews::{Begun, Move};
pub use change_runs::NeededElsewhere;
pub use checkpoints::NewCheckpoint;
pub use documents::{DocumentVersion, NewDocument};
pub use error::{StoreError, StoreResult};
pub use events::{event_kinds, NewEvent};
pub use inbox::NewDrop;
pub use library::{ItemDraft, ItemVersion};
pub use library_files::LibraryApply;
pub use library_sources::{ItemOrigin, SourceDraft, TakenItem};
pub use milestones::NewMilestone;
pub use permissions::NewPermission;
pub use project_messages::LinkedProject;
pub use projects::{NewProject, ProjectStats};
pub use resumes::TaskResume;
pub use returns::TaskReturn;
pub use runs::NewRun;
pub use sessions::{NewSession, BY_HAND};
pub use spent::{SpentRun, Used};
pub use standing_still::{EndedProject, WaitingTask};
pub use tasks::{NewTask, TaskPatch};
pub use workspace_runs::NewWorkspaceRun;

/// Database file name inside the app data directory.
pub const DB_FILE_NAME: &str = "lodestone.db";

static MIGRATIONS: Migrator = sqlx::migrate!("../../migrations");

/// Longest workspace or project name, in characters.
pub const MAX_NAME_CHARS: usize = 120;

/// Trims a name and checks that it is usable. `entity` starts the message, e.g. `Project`.
fn valid_name(entity: &str, name: &str) -> StoreResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(StoreError::Invalid(format!(
            "{entity} name cannot be empty."
        )));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(StoreError::Invalid(format!(
            "{entity} name can have at most {MAX_NAME_CHARS} characters."
        )));
    }
    Ok(name.to_owned())
}

/// Handle to the Lodestone database. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Store {
    pool: SqlitePool,
}

impl Store {
    /// Opens (creating if needed) the database at `path`, enables WAL and
    /// foreign keys, and applies pending migrations.
    pub async fn open(path: &Path) -> StoreResult<Self> {
        let store = Self::connect(path).await?;
        store.migrate().await?;
        Ok(store)
    }

    /// Like [`Store::open`], but when an update is about to change an existing
    /// database, first copies it to `backup_dir`. Without that copy it does not migrate.
    pub async fn open_with_backup(path: &Path, backup_dir: &Path) -> StoreResult<Self> {
        let store = Self::connect(path).await?;
        if backup::last_migration(&store).await? > MIGRATIONS.iter().map(|m| m.version).max() {
            store.close().await;
            return Err(StoreError::Newer);
        }
        backup::backup_before_update(&store, &MIGRATIONS, backup_dir).await?;
        store.migrate().await?;
        Ok(store)
    }

    async fn connect(path: &Path) -> StoreResult<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(options)
            .await?;
        Ok(Self { pool })
    }

    async fn migrate(&self) -> StoreResult<()> {
        MIGRATIONS.run(&self.pool).await?;
        self.fill_key_prefixes().await
    }

    /// Starts a transaction that will write. It takes the write lock at once and waits its
    /// turn: a transaction that reads first and writes later fails when another one wrote in between.
    pub(crate) async fn begin_write(&self) -> StoreResult<Transaction<'static, Sqlite>> {
        Ok(self.pool.begin_with("BEGIN IMMEDIATE").await?)
    }

    /// Opens the database of a Lodestone that is running, for a program that it started. It must
    /// be there already, and its schema is not changed.
    pub async fn open_existing(path: &Path) -> StoreResult<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(2)
            .connect_with(options)
            .await?;
        Ok(Self { pool })
    }

    /// Opens an existing database read-only, without migrating, to look at a backup.
    pub(crate) async fn open_read_only(path: &Path) -> StoreResult<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .read_only(true)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(2));
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        Ok(Self { pool })
    }

    /// The file of the database.
    pub async fn file(&self) -> StoreResult<PathBuf> {
        let query = "SELECT file FROM pragma_database_list WHERE name = 'main'";
        let file: String = sqlx::query_scalar(query).fetch_one(&self.pool).await?;
        Ok(file.into())
    }

    /// The underlying pool, for advanced callers and tests.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Closes every connection.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

/// Generates a new ULID string.
pub fn new_id() -> String {
    ulid::Ulid::generate().to_string()
}

/// Current time in Unix milliseconds.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod migration_tests {
    use super::*;

    /// Plans that were approved before Lodestone could work on them.
    #[tokio::test]
    async fn an_older_plan_without_work_begins_on_the_branch_that_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILE_NAME);
        let old = Store::connect(&path).await.unwrap();
        let before = Migrator {
            migrations: MIGRATIONS.iter().take(6).cloned().collect(),
            ..Migrator::DEFAULT
        };
        before.run(&old.pool).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO workspaces (id, name, created_at, updated_at) VALUES ('w', 'Acme', 1, 1);
             INSERT INTO projects (id, workspace_id, name, root_path, created_at, updated_at)
                VALUES ('p', 'w', 'billing-api', '/a', 1, 1);
             INSERT INTO milestones (id, project_id, title, created_at, updated_at)
                VALUES ('m', 'p', 'Rates', 123, 123), ('n', 'p', 'Texts', 456, 456);
             INSERT INTO tasks (id, project_id, milestone_id, title, status, commit_sha, created_at, updated_at)
                VALUES ('t', 'p', 'n', 'Texts', 'done', 'abc', 456, 456);",
        )
        .execute(&old.pool)
        .await
        .unwrap();
        old.close().await;
        let store = Store::open(&path).await.unwrap();
        let milestone = store.get_milestone("m").await.unwrap();
        assert_eq!(milestone.branch, "");
        // One with commits keeps the branch that they are on.
        let other = store.get_milestone("n").await.unwrap();
        assert_eq!(other.branch, "lodestone/plan-456");
        assert_ne!(milestone.plan, other.plan);
        assert_eq!(store.get_project("p").await.unwrap().trusted_at, None);
    }

    /// The first links had only a note, which was their name when nothing else was known.
    #[tokio::test]
    async fn an_older_link_gets_a_title() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILE_NAME);
        let old = Store::connect(&path).await.unwrap();
        let before = Migrator {
            migrations: MIGRATIONS
                .iter()
                .filter(|m| m.version < 20261223000013)
                .cloned()
                .collect(),
            ..Migrator::DEFAULT
        };
        before.run(&old.pool).await.unwrap();
        let long = "é".repeat(130);
        for (id, note) in [
            ("1", "invoice.paid"),
            ("2", "Invoices\nPaged, 50 per page."),
            ("3", &long),
        ] {
            sqlx::raw_sql(
                "INSERT OR IGNORE INTO workspaces (id, name, created_at, updated_at) VALUES ('w', 'Acme', 1, 1);
                 INSERT OR IGNORE INTO projects (id, workspace_id, name, root_path, created_at, updated_at)
                    VALUES ('a', 'w', 'billing-api', '/a', 1, 1), ('b', 'w', 'mobile', '/b', 1, 1);",
            )
            .execute(&old.pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO project_links (id, from_id, to_id, kind, note, created_at)
                 VALUES (?, 'a', 'b', 'events', ?, 1)",
            )
            .bind(id)
            .bind(note)
            .execute(&old.pool)
            .await
            .unwrap();
        }
        old.close().await;
        let store = Store::open(&path).await.unwrap();
        let links = store.list_project_links("w").await.unwrap();
        let shown: Vec<_> = links.iter().map(|l| (&*l.title, &*l.note)).collect();
        let short = "é".repeat(120);
        let expected = [
            ("invoice.paid", ""),
            ("Invoices", "Invoices\nPaged, 50 per page."),
            (&*short, &*long),
        ];
        assert_eq!(shown, expected);
    }

    /// What a user of the first version has: projects and tasks without keys.
    #[tokio::test]
    async fn an_older_database_gets_task_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILE_NAME);
        let old = Store::connect(&path).await.unwrap();
        let first = Migrator {
            migrations: MIGRATIONS.iter().take(1).cloned().collect(),
            ..Migrator::DEFAULT
        };
        first.run(&old.pool).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO workspaces (id, name, created_at, updated_at) VALUES ('w', 'Acme', 1, 1);
             INSERT INTO projects (id, workspace_id, name, root_path, created_at, updated_at) VALUES
                ('p2', 'w', 'billing-web', '/b', 2, 2), ('p1', 'w', 'billing-api', '/a', 1, 1);
             INSERT INTO tasks (id, project_id, title, created_at, updated_at) VALUES
                ('z', 'p1', 'first', 5, 5), ('x', 'p2', 'other', 5, 5), ('a', 'p1', 'second', 5, 5);",
        )
        .execute(&old.pool)
        .await
        .unwrap();
        old.close().await;

        for _ in 0..2 {
            let store = Store::open(&path).await.unwrap();
            for (id, key) in [("z", "BIL-1"), ("a", "BIL-2"), ("x", "BIL2-1")] {
                assert_eq!(store.get_task(id).await.unwrap().key, key);
            }
            store.close().await;
        }
        let store = Store::open(&path).await.unwrap();
        let next = NewTask {
            project_id: "p1".into(),
            title: "third".into(),
            ..Default::default()
        };
        assert_eq!(store.create_task(&next).await.unwrap().key, "BIL-3");
    }
}

#[cfg(test)]
pub(crate) mod test_util {
    use super::*;

    /// A store backed by a temp file; keep the `TempDir` alive.
    pub(crate) async fn temp_store() -> (Store, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join(DB_FILE_NAME)).await.unwrap();
        (store, dir)
    }
}

//! Store error type.

use lodestone_domain::enums::ParseEnumError;
use lodestone_domain::TransitionError;

/// Errors from the store.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// A database error.
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),
    /// Applying migrations failed.
    #[error("migration failed: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    /// The database was changed by a version that knows more than this one.
    #[error("A newer version of Lodestone has used this data, and this older one cannot read it.")]
    Newer,
    /// The requested row does not exist.
    #[error("{entity} {id} not found")]
    NotFound {
        /// Entity name, e.g. `task`.
        entity: &'static str,
        /// Requested id.
        id: String,
    },
    /// A status change the state machine forbids.
    #[error(transparent)]
    Transition(#[from] TransitionError),
    /// A stored enum value is not recognized (corrupt or newer database).
    #[error("corrupt row: {0}")]
    BadEnum(#[from] ParseEnumError),
    /// A stored JSON column could not be read or a value could not be written.
    #[error("bad JSON in {column}: {source}")]
    Json {
        /// Column name.
        column: &'static str,
        /// Underlying error.
        source: serde_json::Error,
    },
    /// A request that is invalid for the current data.
    #[error("{0}")]
    Invalid(String),
    /// A filesystem error (backups).
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Result alias for store operations.
pub type StoreResult<T> = Result<T, StoreError>;

impl StoreError {
    /// Shorthand for [`StoreError::NotFound`].
    pub fn not_found(entity: &'static str, id: impl Into<String>) -> Self {
        StoreError::NotFound {
            entity,
            id: id.into(),
        }
    }
}

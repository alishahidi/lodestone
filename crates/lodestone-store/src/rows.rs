//! Helpers that convert between SQLite column values and domain types.

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::error::{StoreError, StoreResult};

/// Parses a JSON TEXT column.
pub(crate) fn from_json<T: DeserializeOwned>(column: &'static str, raw: &str) -> StoreResult<T> {
    serde_json::from_str(raw).map_err(|source| StoreError::Json { column, source })
}

/// Serializes a value for a JSON TEXT column.
pub(crate) fn to_json<T: Serialize + ?Sized>(
    column: &'static str,
    value: &T,
) -> StoreResult<String> {
    serde_json::to_string(value).map_err(|source| StoreError::Json { column, source })
}

/// Parses an enum stored as TEXT.
pub(crate) fn parse<T>(raw: &str) -> StoreResult<T>
where
    T: std::str::FromStr<Err = lodestone_domain::enums::ParseEnumError>,
{
    Ok(raw.parse::<T>()?)
}

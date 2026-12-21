//! Key/value app settings (theme, default models, claude path, ...).

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::rows::{from_json, to_json};
use crate::{now_ms, Store, StoreResult};

impl Store {
    /// Reads a JSON app setting, or `None` when unset.
    pub async fn get_setting<T: DeserializeOwned>(&self, key: &str) -> StoreResult<Option<T>> {
        let raw = sqlx::query_scalar!("SELECT value FROM app_settings WHERE key = ?", key)
            .fetch_optional(&self.pool)
            .await?;
        raw.map(|r| from_json("app_settings.value", &r)).transpose()
    }

    /// Writes a JSON app setting.
    pub async fn set_setting<T: Serialize + ?Sized>(
        &self,
        key: &str,
        value: &T,
    ) -> StoreResult<()> {
        let raw = to_json("app_settings.value", value)?;
        let now = now_ms();
        sqlx::query!(
            "INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            key,
            raw,
            now
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::test_util::temp_store;

    #[tokio::test]
    async fn round_trip() {
        let (store, _dir) = temp_store().await;
        assert_eq!(store.get_setting::<String>("theme").await.unwrap(), None);
        store.set_setting("theme", "dark").await.unwrap();
        store.set_setting("theme", "light").await.unwrap();
        assert_eq!(
            store
                .get_setting::<String>("theme")
                .await
                .unwrap()
                .as_deref(),
            Some("light")
        );
    }
}

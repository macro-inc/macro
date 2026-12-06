use message_translation_core::TranslationCache;
use redis::AsyncCommands;

/// Redis translation cache. Entries expire after 24 hours.
#[derive(Clone)]
pub struct RedisTranslationCache(pub redis::Client);

impl TranslationCache for RedisTranslationCache {
    type Err = redis::RedisError;

    async fn get(&self, key: &str) -> Result<Option<String>, Self::Err> {
        let mut connection = self.0.get_multiplexed_async_connection().await?;
        connection.get(key).await
    }

    async fn put(&self, key: &str, value: &str) -> Result<(), Self::Err> {
        let mut connection = self.0.get_multiplexed_async_connection().await?;
        connection.set_ex(key, value, 24 * 60 * 60).await
    }
}

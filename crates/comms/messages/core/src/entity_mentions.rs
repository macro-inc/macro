//! The entity mentions a source (a message, a document) records, which let a
//! mentioned entity list what references it.

/// One entity a source mentions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEntityMention {
    /// Mentioned entity type.
    pub entity_type: String,
    /// Mentioned entity id.
    pub entity_id: String,
}

/// Records and forgets the entity mentions a source makes. Object-safe (hosts
/// hold it as `Arc<dyn EntityMentions>`), hence `async_trait`.
#[async_trait::async_trait]
pub trait EntityMentions: Send + Sync + 'static {
    /// Record each of `mentions` against the source, attributed to `user_id`
    /// when given. Returns how many were recorded.
    async fn record_mentions(
        &self,
        source_entity_type: &str,
        source_entity_id: &str,
        user_id: Option<&str>,
        mentions: &[NewEntityMention],
    ) -> Result<u64, rootcause::Report>;

    /// Forget every mention made by any of `source_entity_ids`, whatever the
    /// source's type. Returns how many were removed.
    async fn delete_mentions_by_source(
        &self,
        source_entity_ids: &[String],
    ) -> Result<u64, rootcause::Report>;
}

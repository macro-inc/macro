use crate::{
    models::MessageParent,
    ports::MessageError,
    service::{
        MessageView, MessageWrite, actor_from_receipt, parent_from_receipt, validate_reaction,
    },
};
use entity_access_core::models::{EditAccessLevel, EntityAccessReceipt, RequiredPermission};
use serde::{Deserialize, Serialize};

/// All reactions on one block of a markdown document.
#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct DocumentBlockReactions {
    /// Durable editor node ID.
    pub block_id: String,
    /// Reactions grouped by emoji.
    pub reactions: Vec<DocumentBlockReaction>,
}

/// People who reacted with a particular emoji.
#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct DocumentBlockReaction {
    /// Reaction emoji.
    pub emoji: String,
    /// IDs of users who reacted with this emoji.
    pub users: Vec<String>,
    /// Number of users who reacted with this emoji.
    pub count: usize,
}

/// Realtime invalidation for a committed change to a document block.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct DocumentBlockReactionsChanged {
    /// Document ID.
    pub document_id: String,
    /// Durable editor node ID.
    pub block_id: String,
}

/// Markdown block reaction persistence.
pub trait BlockReactionRepository: Send + Sync + 'static {
    /// Read the file type of a live document.
    fn live_document_file_type(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<String>, MessageError>> + Send;

    /// List the document's reaction groups.
    fn list(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Vec<DocumentBlockReactions>, MessageError>> + Send;

    /// Change one membership and return whether it changed.
    fn set_reaction(
        &self,
        document_id: &str,
        block_id: &str,
        emoji: &str,
        user_id: &str,
        add: bool,
    ) -> impl Future<Output = Result<bool, MessageError>> + Send;

    /// Remove all reactions on the block and return whether any existed.
    fn clear(
        &self,
        document_id: &str,
        block_id: &str,
    ) -> impl Future<Output = Result<bool, MessageError>> + Send;
}

/// Delivers committed invalidations to current document viewers.
pub trait BlockReactionEvents: Send + Sync + 'static {
    /// Publish a committed change.
    fn changed(
        &self,
        parent: &MessageParent,
        event: DocumentBlockReactionsChanged,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// Use cases for reactions on markdown blocks.
#[async_trait::async_trait]
pub trait BlockReactionApi: Send + Sync + 'static {
    /// Read all reaction groups on the document.
    async fn list(
        &self,
        access: EntityAccessReceipt<MessageView>,
    ) -> Result<Vec<DocumentBlockReactions>, MessageError>;

    /// Add or remove the authenticated caller's reaction.
    async fn react(
        &self,
        access: EntityAccessReceipt<MessageWrite>,
        block_id: String,
        emoji: String,
        add: bool,
    ) -> Result<(), MessageError>;

    /// Remove all reactions on the block.
    async fn clear(
        &self,
        access: EntityAccessReceipt<EditAccessLevel>,
        block_id: String,
    ) -> Result<(), MessageError>;
}

/// Orchestrates authorized storage and delivery of markdown block reactions.
pub struct BlockReactionService<R, E> {
    repo: R,
    events: E,
}

impl<R: BlockReactionRepository, E: BlockReactionEvents> BlockReactionService<R, E> {
    /// Compose reaction storage and committed change delivery.
    pub fn new(repo: R, events: E) -> Self {
        Self { repo, events }
    }

    async fn markdown_parent<P: RequiredPermission>(
        &self,
        access: &EntityAccessReceipt<P>,
    ) -> Result<MessageParent, MessageError> {
        let parent = parent_from_receipt(access)?;
        let MessageParent::Document(document_id) = &parent else {
            return Err(MessageError::Forbidden);
        };

        match self
            .repo
            .live_document_file_type(document_id.as_ref())
            .await?
            .as_deref()
        {
            Some("md") => Ok(parent),
            _ => Err(MessageError::NotFound),
        }
    }

    async fn publish(&self, parent: &MessageParent, document_id: &str, block_id: &str) {
        let event = DocumentBlockReactionsChanged {
            document_id: document_id.to_owned(),
            block_id: block_id.to_owned(),
        };
        if self.events.changed(parent, event).await.is_err() {
            tracing::warn!("failed to deliver block reaction invalidation");
        }
    }
}

fn validate_block_id(block_id: &str) -> Result<(), MessageError> {
    // Same rule as a markdown block discussion's anchor: a durable editor node
    // id of 1 to 64 URL-safe characters.
    if block_id.is_empty()
        || block_id.len() > 64
        || !block_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err(MessageError::Invalid("invalid block id"));
    }
    Ok(())
}

#[async_trait::async_trait]
impl<R: BlockReactionRepository, E: BlockReactionEvents> BlockReactionApi
    for BlockReactionService<R, E>
{
    #[tracing::instrument(name = "block_reactions.list", skip_all, fields(document_id = %access.entity().entity_id))]
    async fn list(
        &self,
        access: EntityAccessReceipt<MessageView>,
    ) -> Result<Vec<DocumentBlockReactions>, MessageError> {
        self.markdown_parent(&access).await?;
        self.repo.list(&access.entity().entity_id).await
    }

    #[tracing::instrument(name = "block_reactions.react", skip_all, fields(document_id = %access.entity().entity_id, block_id = tracing::field::Empty))]
    async fn react(
        &self,
        access: EntityAccessReceipt<MessageWrite>,
        block_id: String,
        emoji: String,
        add: bool,
    ) -> Result<(), MessageError> {
        validate_block_id(&block_id)?;
        tracing::Span::current().record("block_id", block_id.as_str());
        validate_reaction(&emoji)?;

        let parent = self.markdown_parent(&access).await?;
        let actor = actor_from_receipt(&access, &parent)?;
        let document_id = &access.entity().entity_id;
        if self
            .repo
            .set_reaction(document_id, &block_id, &emoji, actor.as_ref(), add)
            .await?
        {
            self.publish(&parent, document_id, &block_id).await;
        }
        Ok(())
    }

    #[tracing::instrument(name = "block_reactions.clear", skip_all, fields(document_id = %access.entity().entity_id, block_id = tracing::field::Empty))]
    async fn clear(
        &self,
        access: EntityAccessReceipt<EditAccessLevel>,
        block_id: String,
    ) -> Result<(), MessageError> {
        validate_block_id(&block_id)?;
        tracing::Span::current().record("block_id", block_id.as_str());

        let parent = self.markdown_parent(&access).await?;
        let document_id = &access.entity().entity_id;
        if self.repo.clear(document_id, &block_id).await? {
            self.publish(&parent, document_id, &block_id).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use entity_access_core::models::{
        AccessLevel, Entity, EntityAccessAuth, EntityPermission, EntityType,
    };
    use std::{collections::BTreeSet, sync::Mutex};

    #[derive(Default)]
    struct Repository {
        reactions: Mutex<BTreeSet<(String, String, String, String)>>,
    }

    impl BlockReactionRepository for Repository {
        async fn live_document_file_type(&self, id: &str) -> Result<Option<String>, MessageError> {
            Ok(Some(if id == "markdown" { "md" } else { "pdf" }.to_owned()))
        }

        async fn list(&self, _: &str) -> Result<Vec<DocumentBlockReactions>, MessageError> {
            Ok(Vec::new())
        }

        async fn set_reaction(
            &self,
            document_id: &str,
            block_id: &str,
            emoji: &str,
            user_id: &str,
            add: bool,
        ) -> Result<bool, MessageError> {
            let key = (
                document_id.to_owned(),
                block_id.to_owned(),
                emoji.to_owned(),
                user_id.to_owned(),
            );
            let mut reactions = self.reactions.lock().expect("test reaction storage");
            Ok(if add {
                reactions.insert(key)
            } else {
                reactions.remove(&key)
            })
        }

        async fn clear(&self, document_id: &str, block_id: &str) -> Result<bool, MessageError> {
            let mut reactions = self.reactions.lock().expect("test reaction storage");
            let before = reactions.len();
            reactions
                .retain(|(document, block, _, _)| document != document_id || block != block_id);
            Ok(before != reactions.len())
        }
    }

    #[derive(Default)]
    struct Events(Mutex<Vec<DocumentBlockReactionsChanged>>);

    impl BlockReactionEvents for Events {
        async fn changed(
            &self,
            _: &MessageParent,
            event: DocumentBlockReactionsChanged,
        ) -> Result<(), rootcause::Report> {
            self.0.lock().expect("test events").push(event);
            Ok(())
        }
    }

    fn receipt<P: RequiredPermission>(
        user_id: &str,
        entity_id: &str,
        entity_type: EntityType,
        level: AccessLevel,
    ) -> EntityAccessReceipt<P> {
        EntityAccessReceipt::try_new(
            EntityAccessAuth::Authenticated(
                user_id.to_owned().try_into().expect("valid fixture user"),
            ),
            Entity {
                entity_id: entity_id.to_owned(),
                entity_type,
            },
            EntityPermission::AccessLevel {
                access_level: level,
            },
        )
        .expect("fixture grants required access")
    }

    #[tokio::test]
    async fn reaction_retries_are_quiet_and_removal_is_scoped_to_the_caller() {
        let service = BlockReactionService::new(Repository::default(), Events::default());
        let commenter = receipt::<MessageWrite>(
            "macro|user@example.com",
            "markdown",
            EntityType::Document,
            AccessLevel::Comment,
        );
        let other = receipt::<MessageWrite>(
            "macro|other@example.com",
            "markdown",
            EntityType::Document,
            AccessLevel::Comment,
        );

        for (actor, add) in [
            (commenter.clone(), true),
            (commenter.clone(), true),
            (other, true),
            (commenter.clone(), false),
            (commenter, false),
        ] {
            service
                .react(actor, "abcd_123".to_owned(), "👍".to_owned(), add)
                .await
                .expect("valid reaction");
        }

        let reactions = service
            .repo
            .reactions
            .lock()
            .expect("test reaction storage");
        assert_eq!(
            *reactions,
            BTreeSet::from([(
                "markdown".to_owned(),
                "abcd_123".to_owned(),
                "👍".to_owned(),
                "macro|other@example.com".to_owned()
            )])
        );
        let events = service.events.0.lock().expect("test events");
        assert_eq!(events.len(), 3);
        assert!(
            events
                .iter()
                .all(|event| event.document_id == "markdown" && event.block_id == "abcd_123")
        );
    }

    #[tokio::test]
    async fn clearing_a_block_preserves_other_blocks_and_publishes_once() {
        let service = BlockReactionService::new(Repository::default(), Events::default());
        let commenter = receipt::<MessageWrite>(
            "macro|user@example.com",
            "markdown",
            EntityType::Document,
            AccessLevel::Comment,
        );
        let editor = receipt::<EditAccessLevel>(
            "macro|editor@example.com",
            "markdown",
            EntityType::Document,
            AccessLevel::Edit,
        );
        assert!(
            commenter
                .clone()
                .try_into_requirement::<EditAccessLevel>()
                .is_err()
        );

        for (block, emoji) in [("abcd_123", "👍"), ("abcd_123", "❤️"), ("block456", "👍")] {
            service
                .react(commenter.clone(), block.to_owned(), emoji.to_owned(), true)
                .await
                .expect("valid reaction");
        }
        for _ in 0..2 {
            service
                .clear(editor.clone(), "abcd_123".to_owned())
                .await
                .expect("can clear");
        }
        let reactions = service
            .repo
            .reactions
            .lock()
            .expect("test reaction storage");
        assert_eq!(reactions.len(), 1);
        assert!(reactions.iter().all(|(_, block, _, _)| block == "block456"));
        assert_eq!(service.events.0.lock().expect("test events").len(), 4);
    }

    #[tokio::test]
    async fn rejects_other_entity_types_and_invalid_node_ids_before_writing() {
        let service = BlockReactionService::new(Repository::default(), Events::default());
        let channel = receipt::<MessageView>(
            "macro|user@example.com",
            "00000000-0000-0000-0000-000000000001",
            EntityType::Channel,
            AccessLevel::View,
        );
        assert!(matches!(
            service.list(channel).await,
            Err(MessageError::Forbidden)
        ));
        let pdf = receipt::<MessageView>(
            "macro|user@example.com",
            "pdf",
            EntityType::Document,
            AccessLevel::View,
        );
        assert!(matches!(
            service.list(pdf).await,
            Err(MessageError::NotFound)
        ));

        let viewer = receipt::<MessageView>(
            "macro|user@example.com",
            "markdown",
            EntityType::Document,
            AccessLevel::View,
        );
        assert!(
            viewer
                .clone()
                .try_into_requirement::<MessageWrite>()
                .is_err()
        );
        service
            .list(viewer)
            .await
            .expect("viewers can list reactions");

        let commenter = receipt::<MessageWrite>(
            "macro|user@example.com",
            "markdown",
            EntityType::Document,
            AccessLevel::Comment,
        );
        let too_long = "a".repeat(65);
        for (block, emoji) in [
            ("", "👍"),
            (too_long.as_str(), "👍"),
            ("ab/c1234", "👍"),
            ("abcd_123", "\n"),
        ] {
            assert!(matches!(
                service
                    .react(commenter.clone(), block.to_owned(), emoji.to_owned(), true)
                    .await,
                Err(MessageError::Invalid(_))
            ));
        }
        assert!(
            service
                .repo
                .reactions
                .lock()
                .expect("test reaction storage")
                .is_empty()
        );
        assert!(service.events.0.lock().expect("test events").is_empty());
    }
}

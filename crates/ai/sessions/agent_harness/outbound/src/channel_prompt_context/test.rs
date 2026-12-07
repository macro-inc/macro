use super::*;
use chrono::{DateTime, Utc};
use macro_uuid::Uuid;
use {
    entity_access_core::models::AccessLevel, entity_access_core::models::Entity,
    entity_access_core::models::EntityPermission,
};
use {messages_core::api::MockMessageReader, messages_core::models::Message};

struct Authorizer {
    allowed: bool,
}
impl ContextAuthorizer for Authorizer {
    async fn capability(
        &self,
        actor: &MacroUserIdStr<'static>,
        parent: &MessageParent,
    ) -> Result<EntityAccessReceipt<MessageWrite>> {
        if !self.allowed {
            return Err(HarnessError::PromptContext(rootcause::report!(
                "access revoked"
            )));
        }
        Ok(EntityAccessReceipt::try_new_authenticated_user(
            actor.clone(),
            Entity {
                entity_type: parent.access_entity_type(),
                entity_id: parent.entity_id(),
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Comment,
            },
        )
        .unwrap())
    }
}

fn actor() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("actor@example.com").unwrap()
}
fn origin() -> AnnounceOrigin {
    AnnounceOrigin {
        reply_placement: Default::default(),
        reuse_origin_message: false,
        parent: MessageParent::parse("document", "doc").unwrap(),
        thread_id: Uuid::from_u128(1),
        message_id: Uuid::from_u128(2),
    }
}
fn at(minute: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(1_758_800_000 + minute * 60, 0).unwrap()
}

/// A live message by `email` on `parent`, posted `minute` minutes in.
fn posted(
    parent: &MessageParent,
    id: u128,
    thread: Option<u128>,
    email: &str,
    content: &str,
    minute: i64,
) -> Message {
    Message {
        kind: messages_core::models::MessageKind::Message,
        id: Uuid::from_u128(id),
        parent: parent.clone(),
        thread_id: thread.map(Uuid::from_u128),
        sender_id: channel_sender::ChannelSender::new_from_user(
            MacroUserIdStr::try_from_email(email).unwrap(),
        ),
        triggered_via: None,
        triggered_by: None,
        bot_profile: None,
        mentions: vec![],
        guest_name: None,
        imported_author: None,
        import_order: None,
        content: content.into(),
        created_at: at(minute),
        updated_at: at(minute),
        edited_at: None,
        deleted_at: None,
        attachments: vec![],
        reactions: vec![],
    }
}
fn message() -> Message {
    posted(
        &origin().parent,
        2,
        Some(1),
        "actor@example.com",
        "@agent explain this paragraph",
        5,
    )
}

#[tokio::test]
async fn document_origin_checks_its_parent_capability_and_root() {
    let mut source = MockMessageReader::new();
    source
        .expect_get()
        .once()
        .withf(|access, id| {
            access.entity().entity_type == EntityType::Document
                && access.entity().entity_id == "doc"
                && *id == origin().message_id
        })
        .return_once(|_, _| Ok(message()));
    let adapter =
        MessagePromptContextAdapter::new(Arc::new(source), Arc::new(Authorizer { allowed: true }));
    adapter.authorize_origin(&actor(), &origin()).await.unwrap();
}

#[tokio::test]
async fn initiative_origin_mints_parent_capability_and_rechecks_revocation() {
    let parent = MessageParent::Initiative(Uuid::from_u128(901));
    let origin = AnnounceOrigin {
        parent: parent.clone(),
        ..origin()
    };
    let mut source = MockMessageReader::new();
    let expected_parent = parent.clone();
    source
        .expect_get()
        .once()
        .withf(move |access, _| {
            access.entity().entity_type == EntityType::Initiative
                && access.entity().entity_id == expected_parent.entity_id()
        })
        .return_once(move |_, _| {
            Ok(Message {
                parent,
                ..message()
            })
        });
    let adapter =
        MessagePromptContextAdapter::new(Arc::new(source), Arc::new(Authorizer { allowed: true }));
    adapter.authorize_origin(&actor(), &origin).await.unwrap();
    let revoked = MessagePromptContextAdapter::new(
        Arc::new(MockMessageReader::new()),
        Arc::new(Authorizer { allowed: false }),
    );
    assert!(revoked.authorize_origin(&actor(), &origin).await.is_err());
}

#[tokio::test]
async fn revoked_access_never_reads_message_content() {
    let adapter = MessagePromptContextAdapter::new(
        Arc::new(MockMessageReader::new()),
        Arc::new(Authorizer { allowed: false }),
    );
    assert!(adapter.authorize_origin(&actor(), &origin()).await.is_err());
}

#[tokio::test]
async fn a_claimed_root_or_parent_cannot_link_an_unrelated_session() {
    for (wrong_parent, deleted) in [(false, false), (true, false), (false, true)] {
        let mut source = MockMessageReader::new();
        source.expect_get().once().return_once(move |_, _| {
            let mut message = message();
            if wrong_parent {
                message.parent = MessageParent::parse("document", "other-document").unwrap();
            } else if deleted {
                message.deleted_at = Some(Utc::now());
            } else {
                message.thread_id = Some(Uuid::from_u128(99));
            }
            Ok(message)
        });
        let adapter = MessagePromptContextAdapter::new(
            Arc::new(source),
            Arc::new(Authorizer { allowed: true }),
        );
        assert!(matches!(
            adapter.authorize_origin(&actor(), &origin()).await,
            Err(HarnessError::InvalidOrigin(_))
        ));
    }
}

/// Only a message that is gone or out of reach makes its origin invalid for
/// good; a read that failed may be asked again.
#[tokio::test]
async fn a_failed_read_is_not_mistaken_for_a_gone_message() {
    for (failure, gone) in [
        (MessageError::NotFound, true),
        (MessageError::Forbidden, true),
        (
            MessageError::Repository(rootcause::report!("connection reset")),
            false,
        ),
        (
            MessageError::Contended(rootcause::report!("channel counter lock timed out")),
            false,
        ),
    ] {
        let mut source = MockMessageReader::new();
        source
            .expect_get()
            .once()
            .return_once(move |_, _| Err(failure));
        let adapter = MessagePromptContextAdapter::new(
            Arc::new(source),
            Arc::new(Authorizer { allowed: true }),
        );
        let result = adapter.authorize_origin(&actor(), &origin()).await;
        if gone {
            assert!(matches!(result, Err(HarnessError::InvalidOrigin(_))));
        } else {
            assert!(matches!(result, Err(HarnessError::PromptContext(_))));
        }
    }
}

#[test]
fn an_access_check_that_could_not_answer_is_not_a_refusal() {
    assert!(matches!(
        access_refused(AccessError::Unauthorized),
        HarnessError::InvalidOrigin(_)
    ));
    assert!(matches!(
        access_refused(AccessError::Unavailable(rootcause::report!(
            "pool timed out"
        ))),
        HarnessError::PromptContext(_)
    ));
}

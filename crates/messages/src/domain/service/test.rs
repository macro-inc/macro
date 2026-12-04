use super::*;
use chrono::Utc;
use entity_access::domain::models::{AccessLevel, EntityAccessAuth};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

mod call_retries;
mod call_roots;
mod changes;
mod client_retries;
mod event_posts;
mod guest_chat;
mod initiative;
mod media_sizes;
mod sequences;
mod thread_reads;

#[derive(Clone)]
struct Repo {
    change_log: crate::domain::changes::ChannelChangeLog,
    changed_messages: Vec<crate::domain::changes::ChannelMessageChange>,
    change_reads: Arc<Mutex<Vec<Vec<Uuid>>>>,
    message: Message,
    replies: Vec<Message>,
    state: ThreadState,
    deletes: Arc<Mutex<Vec<Uuid>>>,
    thread_deletes: Arc<Mutex<Vec<Uuid>>>,
    creates: Arc<Mutex<Vec<CreateMessage>>>,
    edits: Arc<Mutex<Vec<EditMessage>>>,
    mutation_seq: Option<i64>,
    /// Committed `(user, emoji)` reactions on `message`.
    reactions: Arc<Mutex<std::collections::HashSet<(String, String)>>>,
    file_type: Option<String>,
    concurrent_create: bool,
    client_message_id: Option<Uuid>,
    call_thread: Option<CallThreadFacts>,
    call_statuses: HashMap<Uuid, CallEntryStatus>,
    /// Reads of the channel counter and of single messages, in order.
    reads: Arc<Mutex<Vec<&'static str>>>,
}

impl Repo {
    fn committed_seq(&self, parent: &MessageParent) -> Option<i64> {
        match parent {
            MessageParent::Channel(_) => self.mutation_seq,
            _ => None,
        }
    }

    /// A committed teardown tombstones the root and every reply in one
    /// statement, so reads that follow it see the whole discussion gone.
    fn torn_down(&self, root: Uuid) -> bool {
        self.thread_deletes.lock().unwrap().contains(&root)
    }
}

impl MessageRepository for Repo {
    async fn channel_seq(&self, _: Uuid) -> Result<i64, MessageError> {
        self.reads.lock().unwrap().push("seq");
        Ok(self.change_log.seq)
    }

    async fn channel_change_log(
        &self,
        _: Uuid,
        after: i64,
    ) -> Result<crate::domain::changes::ChannelChangeLog, MessageError> {
        let mut log = self.change_log.clone();
        log.changes.retain(|change| change.seq > after);
        Ok(log)
    }

    async fn load_channel_message_changes(
        &self,
        _: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<crate::domain::changes::ChannelMessageChange>, MessageError> {
        use crate::domain::changes::ChannelMessageChange;
        self.change_reads.lock().unwrap().push(ids.to_vec());
        let roots: Vec<_> = self
            .changed_messages
            .iter()
            .filter_map(|change| match change {
                ChannelMessageChange::Reply { message } if ids.contains(&message.id) => {
                    message.thread_id
                }
                _ => None,
            })
            .collect();
        Ok(self
            .changed_messages
            .iter()
            .filter(|change| ids.contains(&change.id()) || roots.contains(&change.id()))
            .cloned()
            .collect())
    }

    async fn account_display_names(
        &self,
        _: &[String],
    ) -> Result<HashMap<String, String>, MessageError> {
        Ok(HashMap::from([(
            "macro|author@example.com".into(),
            "Author Example".into(),
        )]))
    }
    async fn call_thread_facts(&self, _: Uuid) -> Result<Option<CallThreadFacts>, MessageError> {
        Ok(self.call_thread.clone())
    }

    async fn call_entry_statuses(
        &self,
        _: &[Uuid],
    ) -> Result<HashMap<Uuid, CallEntryStatus>, MessageError> {
        Ok(self.call_statuses.clone())
    }

    async fn document_file_type(&self, _: &str) -> Result<Option<String>, MessageError> {
        Ok(self.file_type.clone())
    }

    async fn preceding(
        &self,
        _: &MessageParent,
        _: Uuid,
        _: u16,
    ) -> Result<Vec<Message>, MessageError> {
        unimplemented!()
    }
    async fn replies(
        &self,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<Vec<Message>, MessageError> {
        if self.torn_down(root) {
            return Ok(vec![]);
        }
        Ok(self
            .replies
            .iter()
            .filter(|reply| reply.parent == *parent && reply.thread_id == Some(root))
            .cloned()
            .collect())
    }
    async fn root(
        &self,
        parent: &MessageParent,
        root_id: Uuid,
    ) -> Result<Option<MessageListItem>, MessageError> {
        Ok(self
            .timeline(
                parent,
                MessageTimelineQuery {
                    ids: vec![root_id],
                    ..Default::default()
                },
            )
            .await?
            .items
            .pop())
    }
    async fn thread_page(
        &self,
        parent: &MessageParent,
        root_id: Uuid,
        _: MessageThreadQuery,
    ) -> Result<MessageThreadPage, MessageError> {
        Ok(MessageThreadPage {
            root: self
                .root(parent, root_id)
                .await?
                .ok_or(MessageError::NotFound)?,
            replies: self.replies(parent, root_id).await?,
            next_cursor: None,
            previous_cursor: None,
            call: None,
        })
    }
    async fn parent_exists(&self, _: &MessageParent) -> Result<bool, MessageError> {
        Ok(true)
    }
    async fn get(&self, parent: &MessageParent, id: Uuid) -> Result<Option<Message>, MessageError> {
        self.reads.lock().unwrap().push("message");
        if self.concurrent_create && self.creates.lock().unwrap().is_empty() {
            return Ok(None);
        }
        let mut message = std::iter::once(&self.message)
            .chain(&self.replies)
            .find(|message| message.parent == *parent && message.id == id)
            .cloned();
        if let Some(message) = message.as_mut()
            && self.torn_down(message.root_id())
        {
            message.deleted_at.get_or_insert_with(Utc::now);
            message.content.clear();
        }
        if let Some(message) = message.as_mut()
            && self.deletes.lock().unwrap().contains(&message.id)
        {
            message.deleted_at.get_or_insert_with(Utc::now);
            message.content.clear();
        }
        Ok(message)
    }
    async fn get_by_client_message_id(
        &self,
        parent: &MessageParent,
        actor: &ChannelSender<'_>,
        client_message_id: Uuid,
    ) -> Result<Option<Message>, MessageError> {
        if self.client_message_id == Some(client_message_id)
            && self.message.sender_id.as_ref() == actor.as_ref()
        {
            self.get(parent, self.message.id).await
        } else {
            Ok(None)
        }
    }
    async fn thread(
        &self,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<Option<ThreadState>, MessageError> {
        let mut state = (self.message.parent == *parent && self.state.root_id == root)
            .then(|| self.state.clone());
        if let Some(state) = state.as_mut()
            && self.torn_down(root)
        {
            state.deleted_at.get_or_insert_with(Utc::now);
        }
        Ok(state)
    }
    async fn timeline(
        &self,
        parent: &MessageParent,
        query: MessageTimelineQuery,
    ) -> Result<MessagePage, MessageError> {
        let included = self.message.parent == *parent
            && (query.ids.is_empty() || query.ids.contains(&self.message.id))
            && query.cursor.as_ref().is_none_or(|cursor| {
                let key = (self.message.created_at, self.message.id);
                let boundary = (cursor.created_at, cursor.id);
                match query.direction {
                    MessageDirection::Older => key < boundary,
                    MessageDirection::Newer => key > boundary,
                }
            });
        Ok(MessagePage {
            items: if included {
                vec![MessageListItem {
                    message: self.message.clone(),
                    state: self.state.clone(),
                    thread: MessageThreadPreview {
                        reply_count: 0,
                        latest_reply_at: None,
                        preview: vec![],
                    },
                }]
            } else {
                vec![]
            },
            next_cursor: None,
            previous_cursor: None,
        })
    }
    async fn create(&self, command: CreateMessage) -> Result<(Message, Option<i64>), MessageError> {
        if command
            .canonical_root_id
            .is_some_and(|root| self.torn_down(root))
        {
            return Err(MessageError::NotFound);
        }
        if command.input.id == Some(self.message.id)
            || (self.client_message_id.is_some() && command.input.id == self.client_message_id)
        {
            self.creates.lock().unwrap().push(command);
            return Err(MessageError::Conflict);
        }
        let mut message = self.message.clone();
        message.id = command.input.id.unwrap_or(message.id);
        message.parent = command.parent.clone();
        message.sender_id = command.actor.clone();
        message.guest_name = command.guest_name.clone();
        message.content = command.input.content.clone();
        message.mentions = command.input.mentions.clone();
        message.triggered_by = command.triggered_by.clone();
        message.thread_id = command.input.thread_id;
        self.creates.lock().unwrap().push(command);
        let seq = self.committed_seq(&message.parent);
        Ok((message, seq))
    }
    async fn edit(
        &self,
        _: &MessageParent,
        _: Uuid,
        command: EditMessage,
    ) -> Result<(Message, Option<i64>), MessageError> {
        let mut message = self.message.clone();
        message.content = command.content.clone();
        message.mentions = command.mentions.clone();
        self.edits.lock().unwrap().push(command);
        let seq = self.committed_seq(&message.parent);
        Ok((message, seq))
    }
    async fn delete(
        &self,
        parent: &MessageParent,
        id: Uuid,
    ) -> Result<(Message, Option<i64>), MessageError> {
        self.deletes.lock().unwrap().push(id);
        let mut message = self.get(parent, id).await?.ok_or(MessageError::NotFound)?;
        message.deleted_at = Some(Utc::now());
        message.content.clear();
        let seq = self.committed_seq(&message.parent);
        Ok((message, seq))
    }
    async fn react(
        &self,
        parent: &MessageParent,
        _: Uuid,
        user: &str,
        emoji: &str,
        add: bool,
    ) -> Result<ReactionResult, MessageError> {
        // Like the Postgres insert-or-ignore and delete: membership changes at most once.
        let mut reactions = self.reactions.lock().unwrap();
        let reaction = (user.to_owned(), emoji.to_owned());
        let changed = if add {
            reactions.insert(reaction)
        } else {
            reactions.remove(&reaction)
        };
        Ok(ReactionResult {
            seq: if changed {
                self.committed_seq(parent)
            } else {
                None
            },
            message: self.message.clone(),
            changed,
        })
    }
    async fn patch_thread(
        &self,
        parent: &MessageParent,
        _: Uuid,
        patch: ThreadPatch,
    ) -> Result<(ThreadState, Option<i64>), MessageError> {
        let mut state = self.state.clone();
        if let Some(resolved) = patch.resolved {
            state.resolved = resolved;
        }
        if patch.detach_anchor {
            state.anchor = None;
        }
        Ok((state, self.committed_seq(parent)))
    }
    async fn delete_thread(
        &self,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<(ThreadState, Option<i64>), MessageError> {
        self.thread_deletes.lock().unwrap().push(root);
        let mut state = self.state.clone();
        state.deleted_at = Some(Utc::now());
        // A dead thread keeps its Markdown identity so a closed document can
        // still clear the mark; every other anchor is released with the thread.
        if !matches!(state.anchor, Some(ThreadAnchor::Markdown { .. })) {
            state.anchor = None;
        }
        Ok((state, self.committed_seq(parent)))
    }
    async fn resolve_legacy(
        &self,
        _: &MessageParent,
        _: i64,
        _: bool,
    ) -> Result<Option<Uuid>, MessageError> {
        unimplemented!()
    }
}

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<MessageEvent>>>);
impl MessageEventPublisher for Events {
    async fn publish(&self, event: MessageEvent) -> Result<(), rootcause::Report> {
        self.0.lock().unwrap().push(event);
        Ok(())
    }
}

fn fixture() -> Repo {
    let id = Uuid::from_u128(1);
    let user = "macro|author@example.com";
    Repo {
        change_log: Default::default(),
        changed_messages: Vec::new(),
        change_reads: Arc::default(),
        message: Message {
            kind: MessageKind::Message,
            id,
            parent: MessageParent::parse("document", "doc").unwrap(),
            thread_id: None,
            import_order: None,
            sender_id: ChannelSender::try_from(user.to_owned()).unwrap(),
            bot_profile: None,
            mentions: vec![],
            guest_name: None,
            imported_author: Some(ImportedAuthor {
                name: "External PDF author".into(),
            }),
            triggered_via: None,
            triggered_by: None,
            content: "root".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            edited_at: None,
            deleted_at: None,
            attachments: vec![],
            reactions: vec![],
        },
        state: ThreadState {
            root_id: id,
            user_id: user.into(),
            resolved: false,
            anchor: Some(ThreadAnchor::Markdown {
                mark_id: Uuid::from_u128(2),
                marked_text: None,
            }),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            deleted_at: None,
        },
        replies: vec![],
        deletes: Arc::default(),
        thread_deletes: Arc::default(),
        creates: Arc::default(),
        edits: Arc::default(),
        mutation_seq: None,
        reactions: Arc::default(),
        file_type: Some("md".into()),
        concurrent_create: false,
        client_message_id: None,
        call_thread: None,
        call_statuses: HashMap::new(),
        reads: Arc::default(),
    }
}

/// A reply written by someone other than the discussion's author.
fn reply_from(root: &Message, id: u128, sender: &str) -> Message {
    Message {
        id: Uuid::from_u128(id),
        thread_id: Some(root.id),
        import_order: None,
        sender_id: ChannelSender::try_from(sender.to_owned()).unwrap(),
        guest_name: None,
        imported_author: None,
        content: "reply".into(),
        ..root.clone()
    }
}

fn access(user: &str, document: &str, level: AccessLevel) -> EntityAccessReceipt<MessageWrite> {
    EntityAccessReceipt::try_new(
        EntityAccessAuth::Authenticated(user.to_owned().try_into().unwrap()),
        entity_access::domain::models::Entity {
            entity_id: document.into(),
            entity_type: EntityType::Document,
        },
        EntityPermission::AccessLevel {
            access_level: level,
        },
    )
    .unwrap()
}

#[tokio::test]
async fn document_editor_can_detach_another_authors_mark_without_deleting_the_thread() {
    let repo = fixture();
    let events = Events::default();
    let service = MessageService::new(repo.clone(), events.clone());
    let state = service
        .patch_thread(
            access("macro|editor@example.com", "doc", AccessLevel::Edit),
            repo.state.root_id,
            ThreadPatch {
                detach_anchor: true,
                nonce: Some("removed-mark".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(state.anchor.is_none());
    assert!(state.deleted_at.is_none());
    assert_eq!(state.user_id, repo.state.user_id);
    assert!(repo.deletes.lock().unwrap().is_empty());
    let events = events.0.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].nonce.as_deref(), Some("removed-mark"));
    assert!(
        matches!(&events[0].change, MessageChange::ThreadUpdated { state } if state.anchor.is_none() && state.deleted_at.is_none())
    );
}

#[tokio::test]
async fn commenters_can_resolve_but_cannot_detach_document_text() {
    let repo = fixture();
    let events = Events::default();
    let service = MessageService::new(repo.clone(), events.clone());
    let result = service
        .patch_thread(
            access("macro|author@example.com", "doc", AccessLevel::Comment),
            repo.state.root_id,
            ThreadPatch {
                detach_anchor: true,
                ..Default::default()
            },
        )
        .await;
    assert!(matches!(result, Err(MessageError::Forbidden)));
    assert!(events.0.lock().unwrap().is_empty());
    let state = service
        .patch_thread(
            access("macro|author@example.com", "doc", AccessLevel::Comment),
            repo.state.root_id,
            ThreadPatch {
                resolved: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(state.resolved);
    assert_eq!(state.anchor, repo.state.anchor);
}

#[tokio::test]
async fn thread_patch_cannot_detach_non_markdown_anchors() {
    for anchor in [
        ThreadAnchor::PdfHighlight {
            anchor_id: Uuid::from_u128(3),
            marked_text: None,
        },
        ThreadAnchor::Spreadsheet {
            sheet_id: "sheet-1".into(),
            sheet_name: "Budget".into(),
            range: "B4:C9".into(),
        },
        ThreadAnchor::Fig {
            page_id: "0:1".into(),
            node_id: Some("12:34".into()),
            x: 4.0,
            y: 8.0,
        },
    ] {
        let mut repo = fixture();
        repo.state.anchor = Some(anchor);
        let events = Events::default();
        let service = MessageService::new(repo.clone(), events.clone());
        let result = service
            .patch_thread(
                access("macro|editor@example.com", "doc", AccessLevel::Edit),
                repo.state.root_id,
                ThreadPatch {
                    detach_anchor: true,
                    ..Default::default()
                },
            )
            .await;
        assert!(matches!(result, Err(MessageError::Invalid(_))));
        assert!(events.0.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn deleting_a_document_root_deletes_the_whole_discussion() {
    let mut repo = fixture();
    repo.replies = vec![reply_from(&repo.message, 7, "macro|other@example.com")];
    let events = Events::default();
    let service = MessageService::new(repo.clone(), events.clone());
    let message = service
        .delete(
            access("macro|author@example.com", "doc", AccessLevel::Comment),
            repo.message.id,
            Some("nonce".into()),
        )
        .await
        .unwrap();
    assert!(message.deleted_at.is_some());
    assert!(message.content.is_empty());
    assert_eq!(*repo.thread_deletes.lock().unwrap(), vec![repo.message.id]);
    // The teardown covers the root, so no second single-message delete runs.
    assert!(repo.deletes.lock().unwrap().is_empty());
    {
        let published = events.0.lock().unwrap();
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].nonce.as_deref(), Some("nonce"));
        assert!(
            matches!(&published[0].change, MessageChange::ThreadUpdated { state } if state.deleted_at.is_some())
        );
    }
    // Another author's replies go with the discussion instead of outliving it.
    let view = access("macro|other@example.com", "doc", AccessLevel::Comment)
        .try_into_requirement()
        .unwrap();
    assert!(matches!(
        service.get_thread(view, repo.message.id).await,
        Err(MessageError::NotFound)
    ));
    let mut input = post_input();
    input.thread_id = Some(repo.message.id);
    assert!(matches!(
        service
            .post(
                access("macro|other@example.com", "doc", AccessLevel::Comment),
                input
            )
            .await,
        Err(MessageError::NotFound)
    ));
}

#[tokio::test]
async fn a_reply_author_can_delete_their_reply_but_not_the_root_above_it() {
    let mut repo = fixture();
    repo.replies = vec![reply_from(&repo.message, 7, "macro|other@example.com")];
    let events = Events::default();
    let service = MessageService::new(repo.clone(), events.clone());
    let denied = service
        .delete(
            access("macro|other@example.com", "doc", AccessLevel::Comment),
            repo.message.id,
            None,
        )
        .await;
    assert!(matches!(denied, Err(MessageError::Forbidden)));
    assert!(repo.thread_deletes.lock().unwrap().is_empty());
    assert!(events.0.lock().unwrap().is_empty());
    let tombstone = service
        .delete(
            access("macro|other@example.com", "doc", AccessLevel::Comment),
            repo.replies[0].id,
            None,
        )
        .await
        .unwrap();
    assert!(tombstone.deleted_at.is_some());
    assert_eq!(*repo.deletes.lock().unwrap(), vec![repo.replies[0].id]);
    assert!(repo.thread_deletes.lock().unwrap().is_empty());
    let published = events.0.lock().unwrap();
    assert!(matches!(
        published[0].change,
        MessageChange::MessageDeleted { .. }
    ));
}

#[tokio::test]
async fn document_owner_can_delete_another_authors_reply() {
    let mut repo = fixture();
    repo.replies = vec![reply_from(&repo.message, 7, "macro|other@example.com")];
    let service = MessageService::new(repo.clone(), Events::default());
    let denied = service
        .delete(
            access("macro|editor@example.com", "doc", AccessLevel::Edit),
            repo.replies[0].id,
            None,
        )
        .await;
    assert!(matches!(denied, Err(MessageError::Forbidden)));
    assert!(repo.deletes.lock().unwrap().is_empty());
    service
        .delete(
            access("macro|owner@example.com", "doc", AccessLevel::Owner),
            repo.replies[0].id,
            None,
        )
        .await
        .unwrap();
    assert_eq!(*repo.deletes.lock().unwrap(), vec![repo.replies[0].id]);
    assert!(repo.thread_deletes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn other_commenter_cannot_delete_but_parent_owner_can_moderate() {
    let repo = fixture();
    let service = MessageService::new(repo.clone(), Events::default());
    let denied = service
        .delete(
            access("macro|other@example.com", "doc", AccessLevel::Comment),
            repo.message.id,
            None,
        )
        .await;
    assert!(matches!(denied, Err(MessageError::Forbidden)));
    assert!(repo.deletes.lock().unwrap().is_empty());
    assert!(repo.thread_deletes.lock().unwrap().is_empty());
    service
        .delete(
            access("macro|owner@example.com", "doc", AccessLevel::Owner),
            repo.message.id,
            None,
        )
        .await
        .unwrap();
    assert_eq!(*repo.thread_deletes.lock().unwrap(), vec![repo.message.id]);
}

#[tokio::test]
async fn a_channel_root_keeps_its_thread_and_its_tombstone() {
    let mut repo = fixture();
    // The fixture's author is the principal `channel_access` authenticates.
    repo.message.parent = MessageParent::Channel(Uuid::from_u128(20));
    repo.replies = vec![reply_from(&repo.message, 7, "macro|other@example.com")];
    let events = Events::default();
    let service = MessageService::new(repo.clone(), events.clone());
    let message = service
        .delete(channel_access(), repo.message.id, None)
        .await
        .unwrap();
    assert!(message.deleted_at.is_some());
    assert_eq!(*repo.deletes.lock().unwrap(), vec![repo.message.id]);
    assert!(repo.thread_deletes.lock().unwrap().is_empty());
    {
        let published = events.0.lock().unwrap();
        assert_eq!(published.len(), 1);
        assert!(matches!(
            published[0].change,
            MessageChange::MessageDeleted { .. }
        ));
    }
    // The conversation under it continues: the replies stay live and repliable.
    let mut input = post_input();
    input.thread_id = Some(repo.message.id);
    service.post(channel_access(), input).await.unwrap();
}

#[tokio::test]
async fn receipt_for_another_parent_cannot_authorize_a_message() {
    let repo = fixture();
    let service = MessageService::new(repo.clone(), Events::default());
    let denied = service
        .delete(
            access("macro|author@example.com", "different", AccessLevel::Owner),
            repo.message.id,
            None,
        )
        .await;
    assert!(matches!(denied, Err(MessageError::NotFound)));
    assert!(repo.deletes.lock().unwrap().is_empty());
}

#[test]
fn email_access_cannot_authorize_message_operations() {
    let receipt = EntityAccessReceipt::<MessageWrite>::try_new(
        EntityAccessAuth::Authenticated("macro|author@example.com".to_owned().try_into().unwrap()),
        entity_access::domain::models::Entity {
            entity_id: Uuid::from_u128(1).to_string(),
            entity_type: EntityType::EmailThread,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Owner,
        },
    )
    .unwrap();
    assert!(matches!(
        parent_from_receipt(&receipt),
        Err(MessageError::Forbidden)
    ));
}

#[test]
fn view_access_cannot_mint_a_write_receipt() {
    assert!(!MessageWrite::is_satisfied_by(
        &EntityPermission::AccessLevel {
            access_level: AccessLevel::View
        }
    ));
    assert!(!MessageWrite::is_satisfied_by(
        &EntityPermission::ChannelViewOnly
    ));
    assert!(MessageView::is_satisfied_by(
        &EntityPermission::ChannelViewOnly
    ));
}

#[test]
fn only_root_document_messages_can_have_anchors() {
    let mut input = PostMessage {
        id: None,
        attribution: Default::default(),
        notification_policy: Default::default(),
        content: "test".into(),
        thread_id: None,
        anchor: Some(NewThreadAnchor::Markdown {
            mark_id: Uuid::from_u128(1),
            marked_text: None,
        }),
        mentions: vec![],
        attachments: vec![],
        nonce: None,
    };
    assert!(validate_post(&MessageParent::Channel(Uuid::from_u128(2)), &input).is_err());
    let doc = MessageParent::parse("document", "doc").unwrap();
    assert!(validate_post(&doc, &input).is_ok());
    input.thread_id = Some(Uuid::from_u128(3));
    assert!(validate_post(&doc, &input).is_err());
}

#[tokio::test]
async fn inaccessible_references_are_rejected_before_persistence() {
    let service = MessageService::new(fixture(), Events::default());
    let attachment = NewAttachment {
        entity_type: "document".into(),
        entity_id: "private-document".into(),
        width: None,
        height: None,
    };
    let input = PostMessage {
        id: None,
        attribution: Default::default(),
        notification_policy: Default::default(),
        content: "Look here".into(),
        thread_id: None,
        anchor: None,
        mentions: vec![],
        attachments: vec![attachment.clone()],
        nonce: None,
    };
    // Repo::create is deliberately unimplemented: a rejected request must never reach it.
    assert!(matches!(
        service
            .post(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                input
            )
            .await,
        Err(MessageError::Forbidden)
    ));
    let edit = MessagePatch {
        content: Some("replacement".into()),
        attachments: AttachmentChange::Replace(vec![attachment]),
        ..Default::default()
    };
    assert!(matches!(
        service
            .patch(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                Uuid::from_u128(1),
                edit
            )
            .await,
        Err(MessageError::Forbidden)
    ));
}

#[tokio::test]
async fn voice_memo_attachments_must_name_a_static_file() {
    let service = MessageService::new(fixture(), Events::default());
    let input = PostMessage {
        id: None,
        attribution: Default::default(),
        notification_policy: Default::default(),
        content: String::new(),
        thread_id: None,
        anchor: None,
        mentions: vec![],
        attachments: vec![NewAttachment {
            entity_type: "static/audio".into(),
            entity_id: "not-a-static-file".into(),
            width: None,
            height: None,
        }],
        nonce: None,
    };
    // Repo::create is deliberately unimplemented: a rejected request must never reach it.
    assert!(matches!(
        service
            .post(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                input
            )
            .await,
        Err(MessageError::Invalid("invalid media identifier"))
    ));
}

#[tokio::test]
async fn user_mentions_do_not_require_or_grant_parent_sharing() {
    let service = MessageService::new(fixture(), Events::default());
    let mentions = vec![SimpleMention {
        entity_type: "user".into(),
        entity_id: "macro|unshared@example.com".into(),
    }];
    // Mention identity validation is separate from delivery authorization. The
    // delivery tests prove this recipient is excluded without parent access.
    service
        .validate_references(
            &access("macro|author@example.com", "doc", AccessLevel::Comment),
            mentions.clone(),
            &[],
        )
        .await
        .unwrap();
    let invalid = vec![SimpleMention {
        entity_type: "user".into(),
        entity_id: "arbitrary-string".into(),
    }];
    assert!(matches!(
        service
            .validate_references(
                &access("macro|author@example.com", "doc", AccessLevel::Comment),
                invalid,
                &[]
            )
            .await,
        Err(MessageError::Invalid(_))
    ));
    for sender in [
        "participant:00000000-0000-0000-0000-000000000001",
        "guest|00000000-0000-0000-0000-000000000001",
    ] {
        assert!(matches!(
            service
                .validate_references(
                    &access("macro|author@example.com", "doc", AccessLevel::Comment),
                    vec![SimpleMention {
                        entity_type: "user".into(),
                        entity_id: sender.into(),
                    }],
                    &[],
                )
                .await,
            Err(MessageError::Invalid("invalid mentioned user"))
        ));
    }
}

fn post_input() -> PostMessage {
    PostMessage {
        id: None,
        attribution: Default::default(),
        notification_policy: Default::default(),
        content: "@agent please help".into(),
        thread_id: None,
        anchor: None,
        mentions: vec![],
        attachments: vec![],
        nonce: Some("client-nonce".into()),
    }
}

fn channel_access() -> EntityAccessReceipt<MessageWrite> {
    EntityAccessReceipt::try_new_authenticated_user(
        "macro|author@example.com".to_string().try_into().unwrap(),
        entity_access::domain::models::Entity {
            entity_type: EntityType::Channel,
            entity_id: Uuid::from_u128(20).to_string(),
        },
        EntityPermission::ChannelRole {
            role: entity_access::domain::models::ParticipantRole::Member,
        },
    )
    .unwrap()
}

#[derive(Clone)]
struct ReferenceAccess {
    allowed: bool,
    checked: Arc<Mutex<Vec<(EntityType, String)>>>,
}
impl MessageReferenceAccess for ReferenceAccess {
    fn can_view<'a>(
        &'a self,
        _: &'a EntityAccessAuth,
        kind: EntityType,
        id: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<bool, MessageError>> + Send + 'a>> {
        Box::pin(async move {
            self.checked.lock().unwrap().push((kind, id.into()));
            Ok(self.allowed)
        })
    }
}

#[tokio::test]
async fn editor_reference_tags_are_authorized_for_posts_and_edits() {
    for (tag, entity_type) in [
        ("channel", EntityType::Channel),
        ("form", EntityType::Form),
        ("thread", EntityType::EmailThread),
        ("email", EntityType::EmailThread),
        ("email_thread", EntityType::EmailThread),
        ("call", EntityType::Call),
        ("calendar_event", EntityType::CalendarEvent),
    ] {
        for allowed in [true, false] {
            let mut repo = fixture();
            repo.message.parent = MessageParent::Channel(Uuid::from_u128(20));
            let references = ReferenceAccess {
                allowed,
                checked: Arc::default(),
            };
            let events = Events::default();
            let service = MessageService::new(repo.clone(), events.clone())
                .with_references(references.clone());
            let mut input = post_input();
            input.mentions = vec![SimpleMention {
                entity_type: tag.into(),
                entity_id: Uuid::from_u128(30).to_string(),
            }];
            let posted = service.post(channel_access(), input.clone()).await;
            let edited = service
                .patch(
                    channel_access(),
                    repo.message.id,
                    MessagePatch {
                        content: Some(input.content),
                        mentions: Some(input.mentions.clone()),
                        ..Default::default()
                    },
                )
                .await;
            for result in [posted, edited] {
                let message = result.unwrap();
                if allowed {
                    assert_eq!(message.mentions[0].entity_type, tag);
                } else {
                    assert!(message.mentions.is_empty(), "{tag}: {message:?}");
                }
            }
            // Delivery shares and notifies from the event's mentions, so an unviewable
            // mention must never reach it.
            for event in events.0.lock().unwrap().iter() {
                let (MessageChange::Posted { mentions, .. }
                | MessageChange::Edited { mentions, .. }) = &event.change
                else {
                    panic!("expected post or edit");
                };
                assert_eq!(mentions.len(), usize::from(allowed), "{tag}");
            }
            assert_eq!(repo.creates.lock().unwrap().len(), 1);
            assert_eq!(repo.edits.lock().unwrap().len(), 1);
            assert_eq!(
                *references.checked.lock().unwrap(),
                vec![(entity_type, Uuid::from_u128(30).to_string()); 2]
            );
        }
    }
}

struct GroupMembers;
#[async_trait::async_trait]
impl MessageGroupRecipients for GroupMembers {
    async fn channel_members(
        &self,
        channel: Uuid,
    ) -> Result<Vec<macro_user_id::user_id::MacroUserIdStr<'static>>, MessageError> {
        assert_eq!(channel, Uuid::from_u128(20));
        Ok((0..300)
            .map(|i| {
                macro_user_id::user_id::MacroUserIdStr::try_from_email(&format!(
                    "participant-{i}@example.com"
                ))
                .unwrap()
            })
            .collect())
    }
}

#[tokio::test]
async fn a_group_remains_one_authored_reference_and_resolves_current_recipients_on_post_and_edit() {
    let mut repo = fixture();
    repo.message.parent = MessageParent::Channel(Uuid::from_u128(20));
    let events = Events::default();
    let service =
        MessageService::new(repo.clone(), events.clone()).with_group_recipients(GroupMembers);
    let mut input = post_input();
    input.mentions = vec![
        SimpleMention {
            entity_type: "group".into(),
            entity_id: "here".into(),
        },
        SimpleMention {
            entity_type: "user".into(),
            entity_id: "macro|participant-0@example.com".into(),
        },
    ];
    let posted = service.post(channel_access(), input.clone()).await.unwrap();
    assert_eq!(posted.mentions, input.mentions);
    service
        .patch(
            channel_access(),
            repo.message.id,
            MessagePatch {
                content: Some(input.content.clone()),
                mentions: Some(input.mentions.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    for event in events.0.lock().unwrap().iter() {
        let mentions = match &event.change {
            MessageChange::Posted { mentions, .. } | MessageChange::Edited { mentions, .. } => {
                mentions
            }
            _ => panic!("expected post or edit"),
        };
        assert_eq!(mentions.len(), 300);
        assert!(mentions.iter().all(|mention| mention.entity_type == "user"));
    }
    assert_eq!(repo.edits.lock().unwrap()[0].mentions, input.mentions);
    input.mentions[1].entity_id = "not-a-user".into();
    assert!(matches!(
        service.post(channel_access(), input.clone()).await,
        Err(MessageError::Invalid("invalid mentioned user"))
    ));
    input.mentions[1] = SimpleMention {
        entity_type: "document".into(),
        entity_id: "private".into(),
    };
    assert_eq!(
        service
            .post(channel_access(), input.clone())
            .await
            .unwrap()
            .mentions,
        input.mentions[..1]
    );
    input.mentions = vec![
        SimpleMention {
            entity_type: "user".into(),
            entity_id: "macro|person@example.com".into()
        };
        101
    ];
    assert!(matches!(
        service.post(channel_access(), input).await,
        Err(MessageError::Invalid("too many message references"))
    ));
    assert_eq!(repo.creates.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn document_and_unknown_group_mentions_are_rejected_before_persistence() {
    let repo = fixture();
    let service = MessageService::new(repo.clone(), Events::default());
    let mut input = post_input();
    input.mentions = vec![SimpleMention {
        entity_type: "group".into(),
        entity_id: "here".into(),
    }];
    assert!(
        service
            .post(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                input.clone()
            )
            .await
            .is_err()
    );
    input.mentions[0].entity_id = "everyone".into();
    assert!(service.post(channel_access(), input).await.is_err());
    assert!(repo.creates.lock().unwrap().is_empty());
}

#[tokio::test]
async fn partial_attachment_changes_preserve_unreplaced_body_mentions_and_attachment_metadata() {
    let mut repo = fixture();
    repo.message.mentions = vec![SimpleMention {
        entity_type: "document".into(),
        entity_id: "mentioned".into(),
    }];
    repo.message.attachments = [601, 602]
        .map(|id| MessageAttachment {
            id: Uuid::from_u128(id),
            entity_type: "document".into(),
            entity_id: id.to_string(),
            width: Some(20),
            height: Some(30),
            created_at: Utc::now(),
        })
        .to_vec();
    let service =
        MessageService::new(repo.clone(), Events::default()).with_references(ReferenceAccess {
            allowed: true,
            checked: Arc::default(),
        });
    service
        .patch(
            access("macro|author@example.com", "doc", AccessLevel::Comment),
            repo.message.id,
            MessagePatch {
                attachments: AttachmentChange::Delta {
                    remove: vec![Uuid::from_u128(601)],
                    add: vec![NewAttachment {
                        entity_type: "document".into(),
                        entity_id: "new".into(),
                        width: None,
                        height: None,
                    }],
                },
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let edits = repo.edits.lock().unwrap();
    assert_eq!(edits[0].content, repo.message.content);
    assert_eq!(edits[0].mentions, repo.message.mentions);
    let attachments = edits[0].attachments.as_ref().unwrap();
    assert_eq!(
        attachments
            .iter()
            .map(|a| a.entity_id.as_str())
            .collect::<Vec<_>>(),
        ["602", "new"]
    );
    assert_eq!(attachments[0].width, Some(20));
    assert_eq!(attachments[0].height, Some(30));
}

#[tokio::test]
async fn human_can_post_canonical_agent_mentions_on_documents_and_channels() {
    use entity_access::domain::models::{Entity, ParticipantRole};
    for parent in [
        MessageParent::parse("document", "doc").unwrap(),
        MessageParent::Channel(Uuid::from_u128(20)),
        MessageParent::Initiative(Uuid::from_u128(21)),
        MessageParent::CrmCompany(Uuid::from_u128(22)),
        MessageParent::CrmContact(Uuid::from_u128(23)),
        MessageParent::Call(Uuid::from_u128(24)),
    ] {
        let repo = fixture();
        let events = Events::default();
        let service = MessageService::new(repo.clone(), events.clone());
        let (entity_type, permission) = match parent {
            MessageParent::Document(_)
            | MessageParent::Initiative(_)
            | MessageParent::CrmCompany(_)
            | MessageParent::CrmContact(_) => (
                parent.access_entity_type(),
                EntityPermission::AccessLevel {
                    access_level: AccessLevel::Comment,
                },
            ),
            MessageParent::Call(_) => (
                EntityType::Call,
                EntityPermission::AccessLevel {
                    access_level: AccessLevel::Comment,
                },
            ),
            MessageParent::Channel(_) => (
                EntityType::Channel,
                EntityPermission::ChannelRole {
                    role: ParticipantRole::Member,
                },
            ),
        };
        let receipt = || {
            EntityAccessReceipt::try_new_authenticated_user(
                "macro|author@example.com".to_string().try_into().unwrap(),
                Entity {
                    entity_type,
                    entity_id: parent.entity_id(),
                },
                permission,
            )
            .unwrap()
        };
        let mut input = post_input();
        input.mentions = vec![
            SimpleMention {
                entity_type: "bot".into(),
                entity_id: bot_id::MACRO_NEW_BOT_ID.into_storage_id().to_string(),
            },
            SimpleMention {
                entity_type: "user".into(),
                entity_id: bot_id::MACRO_AI_BOT_ID.into_storage_id().to_string(),
            },
        ];
        let message = service.post(receipt(), input.clone()).await.unwrap();
        assert_eq!(message.parent, parent);
        assert_eq!(message.mentions.len(), 2);
        assert!(message.triggered_by.is_none());
        assert_eq!(
            events.0.lock().unwrap()[0].nonce.as_deref(),
            Some("client-nonce")
        );
        input.mentions[0].entity_id = bot_id::MACRO_NEW_BOT_ID.to_string();
        assert!(matches!(
            service.post(receipt(), input).await,
            Err(MessageError::Invalid(_))
        ));
        assert_eq!(repo.creates.lock().unwrap().len(), 1);
    }
}

struct RawBotMentions;
impl MessageMentionExtractor for RawBotMentions {
    fn extract<'a>(
        &'a self,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<Vec<SimpleMention>, MessageError>> + Send + 'a>>
    {
        Box::pin(async {
            Ok(vec![SimpleMention {
                entity_type: "user".into(),
                entity_id: "macro|mentioned@example.com".into(),
            }])
        })
    }
}

#[tokio::test]
async fn bot_posts_and_edits_extract_mentions_and_preserve_trusted_attribution_and_policy() {
    use entity_access::domain::models::{BotReceiptScope, Entity};
    for parent in [
        MessageParent::parse("document", "doc").unwrap(),
        MessageParent::Call(Uuid::from_u128(1)),
    ] {
        let receipt = || {
            EntityAccessReceipt::try_new_bot(
                bot_id::MACRO_AI_BOT_ID.into_storage_id(),
                BotReceiptScope::User {
                    acting_user: "macro|author@example.com".to_string().try_into().unwrap(),
                },
                Entity {
                    entity_type: parent.access_entity_type(),
                    entity_id: parent.entity_id(),
                },
                EntityPermission::AccessLevel {
                    access_level: AccessLevel::Comment,
                },
            )
            .unwrap()
        };
        let mut repo = fixture();
        repo.message.sender_id = ChannelSender::new_from_bot(bot_id::MACRO_AI_BOT_ID);
        repo.message.parent = parent.clone();
        let events = Events::default();
        let service = MessageService::new(repo.clone(), events.clone())
            .with_mention_extractor(RawBotMentions);
        let mut input = post_input();
        input.notification_policy = PostMessageNotificationPolicy::Silent;
        let posted = service.post(receipt(), input.clone()).await.unwrap();
        assert_eq!(
            posted.triggered_by.as_deref(),
            Some("macro|author@example.com")
        );
        assert_eq!(posted.mentions.len(), 1);
        assert_eq!(posted.parent, parent);
        let canonical_root_id = match parent {
            MessageParent::Call(id) => Some(id),
            _ => None,
        };
        assert_eq!(
            repo.creates.lock().unwrap()[0].canonical_root_id,
            canonical_root_id
        );
        input.attribution = MessageAttribution::Unprompted;
        assert!(
            service
                .post(receipt(), input.clone())
                .await
                .unwrap()
                .triggered_by
                .is_none()
        );
        input.attribution = MessageAttribution::ActingUserVia {
            client: "Claude Code".into(),
        };
        service.post(receipt(), input).await.unwrap();
        {
            let creates = repo.creates.lock().unwrap();
            let via = creates.last().unwrap();
            assert_eq!(
                via.triggered_by.as_deref(),
                Some("macro|author@example.com")
            );
            assert_eq!(via.triggered_via.as_deref(), Some("Claude Code"));
            assert!(creates[0].triggered_via.is_none());
        }
        service
            .patch(
                receipt(),
                posted.id,
                MessagePatch {
                    notification_policy: PatchMessageNotificationPolicy::NotifyAsPostedMessage,
                    content: Some("final @mention".into()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(repo.edits.lock().unwrap()[0].mentions.len(), 1);
        let events = events.0.lock().unwrap();
        assert!(events.iter().all(|event| event.parent == parent));
        assert!(matches!(
            events[0].change,
            MessageChange::Posted {
                notification_policy: PostMessageNotificationPolicy::Silent,
                ..
            }
        ));
        assert!(matches!(
            events[3].change,
            MessageChange::Edited {
                notification_policy: PatchMessageNotificationPolicy::NotifyAsPostedMessage,
                ..
            }
        ));
    }
}

#[tokio::test]
async fn reconciling_an_unchanged_bot_reply_does_not_publish_a_second_completion() {
    let mut repo = fixture();
    let bot = bot_id::MACRO_AI_BOT_ID;
    repo.message.sender_id = ChannelSender::new_from_bot(bot);
    let receipt = EntityAccessReceipt::try_new_bot(
        bot.into_storage_id(),
        entity_access::domain::models::BotReceiptScope::User {
            acting_user: "macro|author@example.com".to_string().try_into().unwrap(),
        },
        access("macro|author@example.com", "doc", AccessLevel::Comment)
            .entity()
            .clone(),
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Comment,
        },
    )
    .unwrap();
    let events = Events::default();
    let service = MessageService::new(repo.clone(), events.clone());
    let result = service
        .patch(
            receipt,
            repo.message.id,
            MessagePatch {
                content: Some(repo.message.content.clone()),
                notification_policy: PatchMessageNotificationPolicy::NotifyAsPostedMessage,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(result.id, repo.message.id);
    assert!(repo.edits.lock().unwrap().is_empty());
    assert!(events.0.lock().unwrap().is_empty());
}

fn bot_receipt() -> EntityAccessReceipt<MessageWrite> {
    EntityAccessReceipt::try_new_bot(
        bot_id::MACRO_AI_BOT_ID.into_storage_id(),
        entity_access::domain::models::BotReceiptScope::User {
            acting_user: "macro|author@example.com".to_string().try_into().unwrap(),
        },
        access("macro|author@example.com", "doc", AccessLevel::Comment)
            .entity()
            .clone(),
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Comment,
        },
    )
    .unwrap()
}

#[tokio::test]
async fn an_agent_types_through_its_bot_naming_the_session() {
    let repo = fixture();
    let events = Events::default();
    let service = MessageService::new(repo, events.clone());
    let agent = AgentTyping {
        session_id: Uuid::from_u128(77),
        phase: AgentTypingPhase::Working,
    };
    service
        .agent_typing(bot_receipt(), None, true, agent)
        .await
        .unwrap();
    let published = events.0.lock().unwrap();
    assert!(
        matches!(
            published.as_slice(),
            [MessageEvent {
                actor,
                change: MessageChange::Typing { thread_id: None, active: true, agent: Some(sent) },
                ..
            }] if actor.starts_with("bot|") && *sent == agent
        ),
        "{published:?}"
    );
}

#[tokio::test]
async fn a_person_cannot_say_an_agent_session_is_typing() {
    let repo = fixture();
    let events = Events::default();
    let service = MessageService::new(repo, events.clone());
    let result = service
        .agent_typing(
            access("macro|author@example.com", "doc", AccessLevel::Comment),
            None,
            true,
            AgentTyping {
                session_id: Uuid::from_u128(77),
                phase: AgentTypingPhase::Thinking,
            },
        )
        .await;
    assert!(matches!(result, Err(MessageError::Forbidden)));
    assert!(events.0.lock().unwrap().is_empty());
}

#[derive(Clone)]
struct StrictRepo {
    inner: Repo,
    parent_exists: bool,
}

impl MessageRepository for StrictRepo {
    async fn channel_seq(&self, id: Uuid) -> Result<i64, MessageError> {
        self.inner.channel_seq(id).await
    }

    async fn channel_change_log(
        &self,
        id: Uuid,
        after: i64,
    ) -> Result<crate::domain::changes::ChannelChangeLog, MessageError> {
        self.inner.channel_change_log(id, after).await
    }

    async fn load_channel_message_changes(
        &self,
        id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<crate::domain::changes::ChannelMessageChange>, MessageError> {
        self.inner.load_channel_message_changes(id, ids).await
    }

    async fn account_display_names(
        &self,
        ids: &[String],
    ) -> Result<HashMap<String, String>, MessageError> {
        self.inner.account_display_names(ids).await
    }
    async fn call_thread_facts(&self, id: Uuid) -> Result<Option<CallThreadFacts>, MessageError> {
        self.inner.call_thread_facts(id).await
    }

    async fn call_entry_statuses(
        &self,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, CallEntryStatus>, MessageError> {
        self.inner.call_entry_statuses(ids).await
    }

    async fn document_file_type(&self, id: &str) -> Result<Option<String>, MessageError> {
        self.inner.document_file_type(id).await
    }

    async fn preceding(
        &self,
        parent: &MessageParent,
        id: Uuid,
        limit: u16,
    ) -> Result<Vec<Message>, MessageError> {
        self.inner.preceding(parent, id, limit).await
    }
    async fn replies(
        &self,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<Vec<Message>, MessageError> {
        self.inner.replies(parent, root).await
    }
    async fn root(
        &self,
        parent: &MessageParent,
        root_id: Uuid,
    ) -> Result<Option<MessageListItem>, MessageError> {
        self.inner.root(parent, root_id).await
    }
    async fn thread_page(
        &self,
        parent: &MessageParent,
        root_id: Uuid,
        query: MessageThreadQuery,
    ) -> Result<MessageThreadPage, MessageError> {
        self.inner.thread_page(parent, root_id, query).await
    }
    async fn parent_exists(&self, _: &MessageParent) -> Result<bool, MessageError> {
        Ok(self.parent_exists)
    }
    async fn get(&self, parent: &MessageParent, id: Uuid) -> Result<Option<Message>, MessageError> {
        self.inner.get(parent, id).await
    }
    async fn get_by_client_message_id(
        &self,
        parent: &MessageParent,
        actor: &ChannelSender<'_>,
        client_message_id: Uuid,
    ) -> Result<Option<Message>, MessageError> {
        self.inner
            .get_by_client_message_id(parent, actor, client_message_id)
            .await
    }
    async fn thread(
        &self,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<Option<ThreadState>, MessageError> {
        self.inner.thread(parent, root).await
    }
    async fn timeline(
        &self,
        parent: &MessageParent,
        query: MessageTimelineQuery,
    ) -> Result<MessagePage, MessageError> {
        self.inner.timeline(parent, query).await
    }
    async fn create(&self, command: CreateMessage) -> Result<(Message, Option<i64>), MessageError> {
        self.inner.create(command).await
    }
    async fn edit(
        &self,
        parent: &MessageParent,
        id: Uuid,
        command: EditMessage,
    ) -> Result<(Message, Option<i64>), MessageError> {
        self.inner.edit(parent, id, command).await
    }
    async fn delete(
        &self,
        parent: &MessageParent,
        id: Uuid,
    ) -> Result<(Message, Option<i64>), MessageError> {
        self.inner.delete(parent, id).await
    }
    async fn react(
        &self,
        parent: &MessageParent,
        id: Uuid,
        user: &str,
        emoji: &str,
        add: bool,
    ) -> Result<ReactionResult, MessageError> {
        self.inner.react(parent, id, user, emoji, add).await
    }
    async fn patch_thread(
        &self,
        parent: &MessageParent,
        root: Uuid,
        patch: ThreadPatch,
    ) -> Result<(ThreadState, Option<i64>), MessageError> {
        self.inner.patch_thread(parent, root, patch).await
    }
    async fn delete_thread(
        &self,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<(ThreadState, Option<i64>), MessageError> {
        self.inner.delete_thread(parent, root).await
    }
    async fn resolve_legacy(
        &self,
        parent: &MessageParent,
        id: i64,
        is_thread: bool,
    ) -> Result<Option<Uuid>, MessageError> {
        self.inner.resolve_legacy(parent, id, is_thread).await
    }
}

#[tokio::test]
async fn a_missing_parent_is_rejected_by_the_service_before_persistence() {
    let repo = StrictRepo {
        inner: fixture(),
        parent_exists: false,
    };
    let events = Events::default();
    let service = MessageService::new(repo.clone(), events.clone());
    let result = service
        .post(
            access("macro|author@example.com", "doc", AccessLevel::Comment),
            post_input(),
        )
        .await;
    assert!(matches!(result, Err(MessageError::NotFound)));
    assert!(repo.inner.creates.lock().unwrap().is_empty());
    assert!(events.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn replies_must_target_a_live_root_in_the_same_parent() {
    // The fixture root lives on document "doc"; a reply from another parent
    // must fail in the service, before the repository sees a create.
    let repo = fixture();
    let events = Events::default();
    let service = MessageService::new(repo.clone(), events.clone());
    let mut cross_parent = post_input();
    cross_parent.thread_id = Some(repo.message.id);
    assert!(matches!(
        service
            .post(
                access(
                    "macro|author@example.com",
                    "other-doc",
                    AccessLevel::Comment
                ),
                cross_parent.clone(),
            )
            .await,
        Err(MessageError::NotFound)
    ));
    assert!(matches!(
        service.post(channel_access(), cross_parent).await,
        Err(MessageError::NotFound)
    ));
    // A reply cannot itself be replied to: only roots own thread state.
    let mut nested = post_input();
    nested.thread_id = Some(Uuid::from_u128(77));
    assert!(matches!(
        service
            .post(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                nested,
            )
            .await,
        Err(MessageError::NotFound)
    ));
    assert!(repo.creates.lock().unwrap().is_empty());
    assert!(events.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn anchors_are_only_accepted_on_document_roots() {
    let mut repo = fixture();
    repo.message.parent = MessageParent::Channel(Uuid::from_u128(20));
    let service = MessageService::new(repo.clone(), Events::default());
    let mut anchored = post_input();
    anchored.anchor = Some(NewThreadAnchor::Markdown {
        mark_id: Uuid::from_u128(5),
        marked_text: None,
    });
    assert!(matches!(
        service.post(channel_access(), anchored.clone()).await,
        Err(MessageError::Invalid(_))
    ));
    let repo = fixture();
    let service = MessageService::new(repo.clone(), Events::default());
    anchored.thread_id = Some(repo.message.id);
    assert!(matches!(
        service
            .post(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                anchored.clone(),
            )
            .await,
        Err(MessageError::Invalid(_))
    ));
    anchored.thread_id = None;
    anchored.anchor = Some(NewThreadAnchor::PdfPlaceable {
        anchor_id: Uuid::from_u128(6),
        page: 0,
        x_pct: 0.1,
        y_pct: 0.1,
        width_pct: 0.0,
        height_pct: 0.1,
    });
    assert!(matches!(
        service
            .post(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                anchored,
            )
            .await,
        Err(MessageError::Invalid(_))
    ));
    assert!(repo.creates.lock().unwrap().is_empty());
}

#[tokio::test]
async fn tombstoned_messages_are_immutable() {
    let mut repo = fixture();
    repo.message.deleted_at = Some(Utc::now());
    let service = MessageService::new(repo.clone(), Events::default());
    let receipt = || access("macro|author@example.com", "doc", AccessLevel::Comment);
    assert!(matches!(
        service
            .patch(
                receipt(),
                repo.message.id,
                MessagePatch {
                    content: Some("edited".into()),
                    ..Default::default()
                },
            )
            .await,
        Err(MessageError::NotFound)
    ));
    assert!(matches!(
        service.delete(receipt(), repo.message.id, None).await,
        Err(MessageError::NotFound)
    ));
    assert!(matches!(
        service
            .react(receipt(), repo.message.id, "👍".into(), true, None)
            .await,
        Err(MessageError::NotFound)
    ));
    assert!(repo.edits.lock().unwrap().is_empty());
    assert!(repo.deletes.lock().unwrap().is_empty());
    // Reads still return the tombstone so clients can render it.
    assert!(
        service
            .get(receipt().try_into_requirement().unwrap(), repo.message.id)
            .await
            .unwrap()
            .deleted_at
            .is_some()
    );
}

#[tokio::test]
async fn display_only_mention_kinds_are_stored_without_authorization() {
    let repo = fixture();
    let checks = ReferenceAccess {
        allowed: false,
        checked: Arc::default(),
    };
    let service =
        MessageService::new(repo.clone(), Events::default()).with_references(checks.clone());
    let mut input = post_input();
    input.mentions = vec![
        SimpleMention {
            entity_type: "date".into(),
            entity_id: "2026-09-15".into(),
        },
        SimpleMention {
            entity_type: "automation".into(),
            entity_id: Uuid::from_u128(9).to_string(),
        },
    ];
    let posted = service
        .post(
            access("macro|author@example.com", "doc", AccessLevel::Comment),
            input.clone(),
        )
        .await
        .unwrap();
    assert_eq!(posted.mentions, input.mentions);
    assert!(checks.checked.lock().unwrap().is_empty());
    input.mentions.push(SimpleMention {
        entity_type: "agent_session".into(),
        entity_id: Uuid::from_u128(10).to_string(),
    });
    assert_eq!(
        service
            .post(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                input.clone(),
            )
            .await
            .unwrap()
            .mentions,
        input.mentions[..2]
    );
    assert_eq!(
        *checks.checked.lock().unwrap(),
        vec![(EntityType::AgentSession, Uuid::from_u128(10).to_string())]
    );
}

#[derive(Clone)]
struct TimelineFacts(Vec<activity::domain::timeline::TimelineActivity>);
impl activity::domain::timeline::ActivityTimeline for TimelineFacts {
    fn read_ids<'a>(
        &'a self,
        query: activity::domain::timeline::ActivityTimelineIdsQuery,
    ) -> std::pin::Pin<
        Box<
            dyn Future<
                    Output = Result<
                        Vec<activity::domain::timeline::TimelineActivity>,
                        activity::domain::timeline::TimelineReadError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            assert_eq!(query.entity_type, activity::EntityType::Channel);
            assert_eq!(query.entity_id, Uuid::from_u128(20).to_string());
            assert_eq!(query.selection, CHANNEL_TIMELINE);
            Ok(self
                .0
                .iter()
                .filter(|row| query.ids.contains(&row.id))
                .cloned()
                .collect())
        })
    }

    fn read<'a>(
        &'a self,
        query: activity::domain::timeline::ActivityTimelineQuery,
    ) -> std::pin::Pin<
        Box<
            dyn Future<
                    Output = Result<
                        Vec<activity::domain::timeline::TimelineActivity>,
                        activity::domain::timeline::TimelineReadError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            assert_eq!(query.entity_type, activity::EntityType::Channel);
            assert_eq!(query.entity_id, Uuid::from_u128(20).to_string());
            assert_eq!(query.selection, CHANNEL_TIMELINE);
            let mut rows: Vec<_> = self
                .0
                .iter()
                .filter(|row| {
                    query.cursor.is_none_or(|cursor| {
                        let key = (row.occurred_at, row.id);
                        if query.newer {
                            key > cursor
                        } else {
                            key < cursor
                        }
                    })
                })
                .cloned()
                .collect();
            rows.sort_by_key(|row| (row.occurred_at, row.id));
            if !query.newer {
                rows.reverse();
            }
            rows.truncate(usize::from(query.limit));
            Ok(rows)
        })
    }
}

/// Records each activity read's limit, to show how much a window reads.
#[derive(Clone)]
struct CountedFacts(TimelineFacts, Arc<Mutex<Vec<u16>>>);
impl activity::domain::timeline::ActivityTimeline for CountedFacts {
    fn read_ids<'a>(
        &'a self,
        query: activity::domain::timeline::ActivityTimelineIdsQuery,
    ) -> std::pin::Pin<
        Box<
            dyn Future<
                    Output = Result<
                        Vec<activity::domain::timeline::TimelineActivity>,
                        activity::domain::timeline::TimelineReadError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        self.0.read_ids(query)
    }

    fn read<'a>(
        &'a self,
        query: activity::domain::timeline::ActivityTimelineQuery,
    ) -> std::pin::Pin<
        Box<
            dyn Future<
                    Output = Result<
                        Vec<activity::domain::timeline::TimelineActivity>,
                        activity::domain::timeline::TimelineReadError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        self.1.lock().unwrap().push(query.limit);
        self.0.read(query)
    }
}

/// A channel message with system activity at the given second offsets.
fn centered_channel(
    offsets: impl IntoIterator<Item = i64>,
) -> (Repo, Vec<activity::domain::timeline::TimelineActivity>) {
    let mut repo = fixture();
    repo.message.parent = MessageParent::Channel(Uuid::from_u128(20));
    repo.state.anchor = None;
    let facts = offsets
        .into_iter()
        .enumerate()
        .map(
            |(id, seconds)| activity::domain::timeline::TimelineActivity {
                id: Uuid::from_u128(1_000 + id as u128),
                actor_id: "macro|author@example.com".into(),
                occurred_at: repo.message.created_at + chrono::Duration::seconds(seconds),
                action: "picture_changed".into(),
                payload: None,
            },
        )
        .collect();
    (repo, facts)
}

async fn around(
    repo: &Repo,
    facts: Vec<activity::domain::timeline::TimelineActivity>,
    limit: u16,
) -> (MessageTimelinePage, Vec<u16>) {
    let reads = Arc::new(Mutex::new(Vec::new()));
    let service = MessageService::new(repo.clone(), Events::default())
        .with_activity(CountedFacts(TimelineFacts(facts), reads.clone()));
    let page = service
        .timeline_entries(
            channel_access()
                .try_into_requirement::<MessageView>()
                .unwrap(),
            MessageTimelineQuery {
                around: Some(repo.message.id),
                limit: Some(limit),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let reads = reads.lock().unwrap().clone();
    (page, reads)
}

#[tokio::test]
async fn centered_window_reads_each_sides_share_not_a_page_per_side() {
    let (repo, facts) = centered_channel((-40..=-1).chain(1..=40));
    let (page, reads) = around(&repo, facts, 51).await;
    let ids = entry_ids(&page);
    assert_eq!(ids.len(), 51);
    assert_eq!(ids[25], repo.message.id, "anchor sits in the middle");
    assert!(page.next_cursor.is_some() && page.previous_cursor.is_some());
    // 25 per side plus one lookahead, instead of 51 per side.
    assert_eq!(reads, [26, 26]);
}

#[tokio::test]
async fn a_short_side_lends_its_room_to_the_other() {
    let (repo, facts) = centered_channel(-10..=-1);
    let (page, reads) = around(&repo, facts, 7).await;
    let ids = entry_ids(&page);
    assert_eq!(ids.len(), 7);
    assert_eq!(ids[0], repo.message.id, "nothing is newer than the anchor");
    assert!(page.next_cursor.is_some() && page.previous_cursor.is_none());
    assert_eq!(reads, [4, 4, 4], "only the older side reads further");

    let (repo, facts) = centered_channel(1..=10);
    let (page, _) = around(&repo, facts, 7).await;
    let ids = entry_ids(&page);
    assert_eq!(ids.len(), 7);
    assert_eq!(ids[6], repo.message.id, "nothing is older than the anchor");
    assert!(page.previous_cursor.is_some() && page.next_cursor.is_none());

    // Both sides short: everything fits and neither side continues.
    let (repo, facts) = centered_channel([-2, -1, 1]);
    let (page, _) = around(&repo, facts, 7).await;
    assert_eq!(entry_ids(&page).len(), 4);
    assert!(page.next_cursor.is_none() && page.previous_cursor.is_none());
}

#[tokio::test]
async fn a_mixed_page_offers_its_cursors_side_only_when_an_entry_lies_there() {
    let mut repo = fixture();
    repo.message.parent = MessageParent::Channel(Uuid::from_u128(20));
    repo.state.anchor = None;
    let fact = |id: u128, seconds| activity::domain::timeline::TimelineActivity {
        id: Uuid::from_u128(100 + id),
        actor_id: "macro|author@example.com".into(),
        occurred_at: repo.message.created_at + chrono::Duration::seconds(seconds),
        action: "picture_changed".into(),
        payload: None,
    };
    let facts = vec![fact(0, -1), fact(1, 1)];
    let service = MessageService::new(repo.clone(), Events::default())
        .with_activity(TimelineFacts(facts.clone()));
    let read = |cursor: MessageCursor, direction| {
        service.timeline_entries(
            channel_access()
                .try_into_requirement::<MessageView>()
                .unwrap(),
            MessageTimelineQuery {
                cursor: Some(cursor),
                direction,
                ..Default::default()
            },
        )
    };
    let at = |seconds| MessageCursor {
        created_at: repo.message.created_at + chrono::Duration::seconds(seconds),
        id: Uuid::from_u128(999),
    };

    // The entries the cursors were taken from are gone: nothing lies beyond.
    let older = read(at(5), MessageDirection::Older).await.unwrap();
    assert_eq!(entry_ids(&older).len(), 3);
    assert!(older.previous_cursor.is_none());
    let newer = read(at(-5), MessageDirection::Newer).await.unwrap();
    assert_eq!(entry_ids(&newer).len(), 3);
    assert!(newer.next_cursor.is_none());

    // An activity on the cursor's side is offered, and so is a message from
    // a page that holds activity alone.
    let older = read(
        MessageCursor {
            created_at: facts[1].occurred_at,
            id: facts[1].id,
        },
        MessageDirection::Older,
    )
    .await
    .unwrap();
    assert_eq!(entry_ids(&older), [repo.message.id, facts[0].id]);
    assert_eq!(older.previous_cursor.unwrap().id, repo.message.id);
    let newer = read(
        MessageCursor {
            created_at: repo.message.created_at,
            id: Uuid::from_u128(0),
        },
        MessageDirection::Newer,
    )
    .await
    .unwrap();
    assert_eq!(entry_ids(&newer), [facts[1].id, repo.message.id]);
    assert!(newer.next_cursor.is_some());
    let only_activity = read(
        MessageCursor {
            created_at: repo.message.created_at,
            id: Uuid::from_u128(0),
        },
        MessageDirection::Older,
    )
    .await
    .unwrap();
    assert_eq!(entry_ids(&only_activity), [facts[0].id]);
    assert_eq!(only_activity.previous_cursor.unwrap().id, facts[0].id);
}

fn entry_ids(page: &MessageTimelinePage) -> Vec<Uuid> {
    page.entries
        .iter()
        .map(|entry| entry.position().1)
        .collect()
}

#[tokio::test]
async fn centered_mixed_timeline_preserves_anchor_and_pages_to_both_ends() {
    let mut repo = fixture();
    repo.message.parent = MessageParent::Channel(Uuid::from_u128(20));
    repo.state.anchor = None;
    let facts: Vec<_> = [-2, -1, 1, 2]
        .into_iter()
        .enumerate()
        .map(
            |(id, seconds)| activity::domain::timeline::TimelineActivity {
                id: Uuid::from_u128(100 + id as u128),
                actor_id: "macro|author@example.com".into(),
                occurred_at: repo.message.created_at + chrono::Duration::seconds(seconds),
                action: "picture_changed".into(),
                payload: None,
            },
        )
        .collect();
    let service = MessageService::new(repo.clone(), Events::default())
        .with_activity(TimelineFacts(facts.clone()));
    let view = || {
        channel_access()
            .try_into_requirement::<MessageView>()
            .unwrap()
    };
    let center = service
        .timeline_entries(
            view(),
            MessageTimelineQuery {
                around: Some(repo.message.id),
                limit: Some(3),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        entry_ids(&center),
        [facts[2].id, repo.message.id, facts[1].id]
    );
    let older = service
        .timeline_entries(
            view(),
            MessageTimelineQuery {
                cursor: center.next_cursor,
                limit: Some(3),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(entry_ids(&older), [facts[0].id]);
    assert!(older.next_cursor.is_none());
    let newer = service
        .timeline_entries(
            view(),
            MessageTimelineQuery {
                direction: MessageDirection::Newer,
                cursor: center.previous_cursor,
                limit: Some(3),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(entry_ids(&newer), [facts[3].id]);
    assert!(newer.previous_cursor.is_none());
    let anchor = service
        .timeline_entries(
            view(),
            MessageTimelineQuery {
                around: Some(repo.message.id),
                limit: Some(1),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(entry_ids(&anchor), [repo.message.id]);
    assert!(anchor.next_cursor.is_some() && anchor.previous_cursor.is_some());

    // The message list stays message-only for clients that never asked for activity.
    let messages = service
        .timeline(view(), MessageTimelineQuery::default())
        .await
        .unwrap();
    assert_eq!(messages.items.len(), 1);
    assert!(messages.next_cursor.is_none());
}

#[tokio::test]
async fn system_timeline_rejects_message_filters_and_keeps_discussions_message_only() {
    let service =
        MessageService::new(fixture(), Events::default()).with_activity(TimelineFacts(vec![]));
    let result = service
        .timeline_entries(
            channel_access()
                .try_into_requirement::<MessageView>()
                .unwrap(),
            MessageTimelineQuery {
                ids: vec![Uuid::from_u128(1)],
                ..Default::default()
            },
        )
        .await;
    assert!(matches!(result, Err(MessageError::Invalid(_))));
    // Tombstones sit on the same keyset, so they combine with activity.
    let result = service
        .timeline_entries(
            channel_access()
                .try_into_requirement::<MessageView>()
                .unwrap(),
            MessageTimelineQuery {
                include_deleted_threads: true,
                ..Default::default()
            },
        )
        .await;
    assert!(result.is_ok());
    let result = service
        .timeline_entries(
            access("macro|author@example.com", "doc", AccessLevel::Comment)
                .try_into_requirement::<MessageView>()
                .unwrap(),
            MessageTimelineQuery::default(),
        )
        .await
        .unwrap();
    assert!(matches!(
        result.entries[..],
        [MessageTimelineEntry::Message { .. }]
    ));
}

#[test]
fn client_ids_must_be_recent_uuid_v7() {
    let now = Utc::now();
    let v7_at = |at: chrono::DateTime<Utc>| {
        Uuid::new_v7(uuid::Timestamp::from_unix(
            uuid::NoContext,
            at.timestamp() as u64,
            at.timestamp_subsec_nanos(),
        ))
    };
    assert!(validate_client_id(v7_at(now), now).is_ok());
    assert!(validate_client_id(v7_at(now - chrono::TimeDelta::hours(23)), now).is_ok());
    assert!(validate_client_id(v7_at(now + chrono::TimeDelta::hours(23)), now).is_ok());
    assert!(matches!(
        validate_client_id(v7_at(now - chrono::TimeDelta::hours(25)), now),
        Err(MessageError::Invalid(_))
    ));
    assert!(matches!(
        validate_client_id(v7_at(now + chrono::TimeDelta::days(30)), now),
        Err(MessageError::Invalid(_))
    ));
    assert!(matches!(
        validate_client_id(Uuid::new_v4(), now),
        Err(MessageError::Invalid(_))
    ));
}

#[tokio::test]
async fn a_reaction_publishes_once_when_added_and_once_when_removed_but_not_on_retries() {
    let repo = fixture();
    let events = Events::default();
    let service = MessageService::new(repo.clone(), events.clone());
    // Add, retry the add, remove, retry the remove.
    for add in [true, true, false, false] {
        let message = service
            .react(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                repo.message.id,
                "👍".into(),
                add,
                Some("reaction-request".into()),
            )
            .await
            .unwrap();
        assert_eq!(message.id, repo.message.id);
    }
    let events = events.0.lock().unwrap();
    let changes: Vec<_> = events
        .iter()
        .map(|event| match &event.change {
            MessageChange::ReactionChanged { emoji, added, .. } => (emoji.as_str(), *added),
            other => panic!("expected a reaction change, got {other:?}"),
        })
        .collect();
    assert_eq!(changes, [("👍", true), ("👍", false)]);

    // The same changes reach the message topic as one added and one removed fact.
    #[cfg(feature = "broker")]
    {
        use crate::outbound::broker::{MessageTopicEvent, topic_events};
        use macro_event_broker::MacroEvent as _;
        let facts: Vec<_> = events
            .iter()
            .flat_map(topic_events)
            .map(|fact| match &fact.event().event {
                MessageTopicEvent::ReactionAdded(metadata) => ("added", metadata.emoji.clone()),
                MessageTopicEvent::ReactionRemoved(metadata) => ("removed", metadata.emoji.clone()),
                other => panic!("expected a reaction fact, got {other:?}"),
            })
            .collect();
        assert_eq!(
            facts,
            [("added", "👍".to_owned()), ("removed", "👍".to_owned())]
        );
    }
}

#[tokio::test]
async fn spreadsheet_anchors_require_a_spreadsheet_root_and_valid_range() {
    for file_type in [
        None,
        Some("md"),
        Some("pdf"),
        Some("xlsx"),
        Some("spreadsheet"),
    ] {
        let mut repo = fixture();
        repo.file_type = file_type.map(str::to_owned);
        let creates = repo.creates.clone();
        let service = MessageService::new(repo, Events::default());
        let mut input = post_input();
        input.anchor = Some(NewThreadAnchor::Spreadsheet {
            sheet_id: "sheet-1".into(),
            sheet_name: "Budget".into(),
            range: "B4:C9".into(),
        });
        let result = service
            .post(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                input.clone(),
            )
            .await;
        assert_eq!(result.is_ok(), file_type == Some("spreadsheet"));
        assert_eq!(
            creates.lock().unwrap().len(),
            usize::from(file_type == Some("spreadsheet"))
        );
        input.thread_id = Some(Uuid::from_u128(1));
        assert!(
            service
                .post(
                    access("macro|author@example.com", "doc", AccessLevel::Comment),
                    input.clone()
                )
                .await
                .is_err()
        );
        input.thread_id = None;
        assert!(validate_post(&MessageParent::Channel(Uuid::from_u128(2)), &input).is_err());
    }
    for range in ["A1", "B4:C9", "Z100:AA101"] {
        assert!(valid_spreadsheet_range(range));
    }
    for range in [
        "",
        "A0",
        "A01",
        "a1",
        "1",
        "A",
        "A1:",
        "A1:B2:C3",
        "Sheet!A1",
        "A-1",
        "A4294967296",
        "ZZZZZZZZZZ1",
    ] {
        assert!(!valid_spreadsheet_range(range), "{range}");
    }
    let mut input = post_input();
    input.anchor = Some(NewThreadAnchor::Spreadsheet {
        sheet_id: " ".into(),
        sheet_name: "Budget".into(),
        range: "A1".into(),
    });
    assert!(validate_post(&MessageParent::parse("document", "doc").unwrap(), &input).is_err());
}

fn fig_anchor(node_id: Option<&str>) -> NewThreadAnchor {
    NewThreadAnchor::Fig {
        page_id: "0:1".into(),
        node_id: node_id.map(str::to_owned),
        x: 12.5,
        y: -3.0,
    }
}

#[tokio::test]
async fn fig_anchors_require_a_design_root() {
    for file_type in [
        None,
        Some("md"),
        Some("pdf"),
        Some("spreadsheet"),
        Some("fig"),
    ] {
        for node_id in [Some("12:34"), None] {
            let mut repo = fixture();
            repo.file_type = file_type.map(str::to_owned);
            let creates = repo.creates.clone();
            let service = MessageService::new(repo, Events::default());
            let mut input = post_input();
            input.anchor = Some(fig_anchor(node_id));
            let result = service
                .post(
                    access("macro|author@example.com", "doc", AccessLevel::Comment),
                    input.clone(),
                )
                .await;
            assert_eq!(result.is_ok(), file_type == Some("fig"), "{file_type:?}");
            assert_eq!(
                creates.lock().unwrap().len(),
                usize::from(file_type == Some("fig"))
            );
            input.thread_id = Some(Uuid::from_u128(1));
            assert!(
                service
                    .post(
                        access("macro|author@example.com", "doc", AccessLevel::Comment),
                        input.clone()
                    )
                    .await
                    .is_err()
            );
        }
    }
    let mut input = post_input();
    input.anchor = Some(NewThreadAnchor::Spreadsheet {
        sheet_id: "sheet-1".into(),
        sheet_name: "Budget".into(),
        range: "A1".into(),
    });
    let mut repo = fixture();
    repo.file_type = Some("fig".into());
    let service = MessageService::new(repo, Events::default());
    assert!(
        service
            .post(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                input
            )
            .await
            .is_err()
    );
}

#[test]
fn fig_anchors_need_bounded_ids_and_finite_positions() {
    let document = MessageParent::parse("document", "doc").unwrap();
    let with = |anchor: NewThreadAnchor| {
        let mut input = post_input();
        input.anchor = Some(anchor);
        validate_post(&document, &input)
    };
    assert!(with(fig_anchor(Some("12:34"))).is_ok());
    assert!(with(fig_anchor(None)).is_ok());
    let limit = "1".repeat(FIG_ANCHOR_ID_LIMIT);
    assert!(with(fig_anchor(Some(&limit))).is_ok());
    let over = format!("{limit}1");
    let invalid = [
        ("", None, 0.0, 0.0),
        (" ", None, 0.0, 0.0),
        ("0:1", Some(""), 0.0, 0.0),
        ("0:1", Some("\t"), 0.0, 0.0),
        ("0:1", Some(over.as_str()), 0.0, 0.0),
        (over.as_str(), None, 0.0, 0.0),
        ("0:1", None, f64::NAN, 0.0),
        ("0:1", None, 0.0, f64::INFINITY),
        ("0:1", Some("1:2"), f64::NEG_INFINITY, 0.0),
    ];
    for (page_id, node_id, x, y) in invalid {
        assert!(
            with(NewThreadAnchor::Fig {
                page_id: page_id.to_owned(),
                node_id: node_id.map(str::to_owned),
                x,
                y,
            })
            .is_err(),
            "{page_id:?} {node_id:?} {x} {y}"
        );
    }
    let mut input = post_input();
    input.anchor = Some(fig_anchor(None));
    assert!(validate_post(&MessageParent::Channel(Uuid::from_u128(2)), &input).is_err());
}

#[tokio::test]
async fn video_anchors_require_a_video_root() {
    for file_type in [None, Some("md"), Some("fig"), Some("mp4"), Some("mov")] {
        let mut repo = fixture();
        repo.file_type = file_type.map(str::to_owned);
        let creates = repo.creates.clone();
        let service = MessageService::new(repo, Events::default());
        let mut input = post_input();
        input.anchor = Some(NewThreadAnchor::Video {
            time_ms: 42_000,
            region: None,
        });
        let is_video = matches!(file_type, Some("mp4" | "mov"));
        let result = service
            .post(
                access("macro|author@example.com", "doc", AccessLevel::Comment),
                input.clone(),
            )
            .await;
        assert_eq!(result.is_ok(), is_video, "{file_type:?}");
        assert_eq!(creates.lock().unwrap().len(), usize::from(is_video));

        // A reply sits at its thread's moment and never carries its own.
        input.thread_id = Some(Uuid::from_u128(1));
        assert!(
            service
                .post(
                    access("macro|author@example.com", "doc", AccessLevel::Comment),
                    input
                )
                .await
                .is_err()
        );
    }
}

#[test]
fn video_anchor_regions_stay_inside_the_frame() {
    let document = MessageParent::parse("document", "doc").unwrap();
    let with = |x: f64, y: f64, width: f64, height: f64| {
        let mut input = post_input();
        input.anchor = Some(NewThreadAnchor::Video {
            time_ms: 0,
            region: Some(VideoRegion {
                x,
                y,
                width,
                height,
            }),
        });
        validate_post(&document, &input)
    };
    assert!(with(0.0, 0.0, 1.0, 1.0).is_ok());
    assert!(with(0.25, 0.5, 0.5, 0.25).is_ok());
    // Reaches the far edge: 0.1 + 0.9 and its like must not fail on a
    // floating-point sum just over one.
    assert!(with(0.1, 0.7, 0.9, 0.3).is_ok());
    assert!(with(0.0063, 0.0063, 0.9937, 0.9937).is_ok());
    let invalid = [
        (-0.1, 0.0, 0.5, 0.5),
        (0.0, -0.1, 0.5, 0.5),
        (0.0, 0.0, 0.0, 0.5),
        (0.0, 0.0, 0.5, 0.0),
        (0.75, 0.0, 0.5, 0.5),
        (0.0, 0.75, 0.5, 0.5),
        (f64::NAN, 0.0, 0.5, 0.5),
        (0.0, 0.0, f64::INFINITY, 0.5),
    ];
    for (x, y, width, height) in invalid {
        assert!(
            with(x, y, width, height).is_err(),
            "{x} {y} {width} {height}"
        );
    }
}

#[test]
fn video_anchors_read_and_write_camel_case() {
    let anchor: NewThreadAnchor = serde_json::from_value(serde_json::json!({
        "type": "video",
        "timeMs": 1500,
        "region": { "x": 0.1, "y": 0.2, "width": 0.3, "height": 0.4 },
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(anchor.reference()).unwrap(),
        serde_json::json!({
            "type": "video",
            "timeMs": 1500,
            "region": { "x": 0.1, "y": 0.2, "width": 0.3, "height": 0.4 },
        })
    );

    let whole_frame: NewThreadAnchor =
        serde_json::from_value(serde_json::json!({ "type": "video", "timeMs": 0 })).unwrap();
    assert_eq!(
        serde_json::to_value(whole_frame.reference()).unwrap(),
        serde_json::json!({ "type": "video", "timeMs": 0 })
    );
}

fn call_receipt<P: RequiredPermission>(
    user: &str,
    call_id: Uuid,
    level: AccessLevel,
) -> Result<EntityAccessReceipt<P>, entity_access::domain::models::AccessError> {
    EntityAccessReceipt::try_new_authenticated_user(
        user.to_owned().try_into().unwrap(),
        entity_access::domain::models::Entity {
            entity_id: call_id.to_string(),
            entity_type: EntityType::Call,
        },
        EntityPermission::AccessLevel {
            access_level: level,
        },
    )
}

#[tokio::test]
async fn call_posts_use_the_canonical_thread_and_reject_another_root() {
    let call_id = Uuid::from_u128(10);
    let repo = fixture();
    let service = MessageService::new(repo.clone(), Events::default());
    for thread_id in [None, Some(call_id)] {
        let mut input = post_input();
        input.thread_id = thread_id;
        service
            .post(
                call_receipt("macro|author@example.com", call_id, AccessLevel::Comment).unwrap(),
                input,
            )
            .await
            .unwrap();
    }
    let creates = repo.creates.lock().unwrap();
    assert_eq!(creates.len(), 2);
    assert!(
        creates
            .iter()
            .all(|command| command.canonical_root_id == Some(call_id))
    );
    drop(creates);
    let mut input = post_input();
    input.thread_id = Some(Uuid::from_u128(11));
    assert!(matches!(
        service
            .post(
                call_receipt("macro|author@example.com", call_id, AccessLevel::Comment).unwrap(),
                input,
            )
            .await,
        Err(MessageError::Invalid(_))
    ));
    assert_eq!(repo.creates.lock().unwrap().len(), 2);
}

#[test]
fn call_viewers_can_read_but_cannot_post() {
    let call_id = Uuid::from_u128(10);
    assert!(
        call_receipt::<MessageView>("macro|viewer@example.com", call_id, AccessLevel::View).is_ok()
    );
    assert!(
        call_receipt::<MessageWrite>("macro|viewer@example.com", call_id, AccessLevel::View)
            .is_err()
    );
    assert!(
        call_receipt::<MessageWrite>("macro|member@example.com", call_id, AccessLevel::Comment)
            .is_ok()
    );
}

#[tokio::test]
async fn call_root_deletion_preserves_chat_and_cannot_delete_other_authors() {
    let mut repo = fixture();
    let call_id = repo.message.id;
    repo.message.parent = MessageParent::Call(call_id);
    repo.state.anchor = None;
    let service = MessageService::new(repo.clone(), Events::default());
    assert!(matches!(
        service
            .delete(
                call_receipt("macro|other@example.com", call_id, AccessLevel::Edit).unwrap(),
                call_id,
                None,
            )
            .await,
        Err(MessageError::Forbidden)
    ));
    service
        .delete(
            call_receipt("macro|author@example.com", call_id, AccessLevel::Comment).unwrap(),
            call_id,
            None,
        )
        .await
        .unwrap();
    assert_eq!(*repo.deletes.lock().unwrap(), vec![call_id]);
    assert!(repo.thread_deletes.lock().unwrap().is_empty());
    service
        .post(
            call_receipt("macro|author@example.com", call_id, AccessLevel::Comment).unwrap(),
            post_input(),
        )
        .await
        .unwrap();
    assert!(matches!(
        service
            .delete_thread(
                call_receipt("macro|author@example.com", call_id, AccessLevel::Owner).unwrap(),
                call_id,
                None,
            )
            .await,
        Err(MessageError::Invalid(_))
    ));
    assert!(matches!(
        service
            .patch_thread(
                call_receipt("macro|author@example.com", call_id, AccessLevel::Owner).unwrap(),
                call_id,
                ThreadPatch {
                    resolved: Some(true),
                    ..Default::default()
                },
            )
            .await,
        Err(MessageError::Invalid(_))
    ));
}

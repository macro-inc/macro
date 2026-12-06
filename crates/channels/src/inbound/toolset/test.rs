use super::{
    ChannelToolContext, ReadChannelMessageContext, ReadChannelMessages, ReadChannelThread,
    channel_mutation_error, channel_name,
    create_channel::{CreateChannel, NewChannelType},
    delete_channel_message::DeleteChannelMessage,
    edit_channel_message::EditChannelMessage,
    manage_channel_participants::{ManageChannelParticipants, ParticipantAction},
    message_mutation_error,
    open_direct_message::OpenDirectMessage,
    parse_participants,
    react_to_channel_message::{ReactToChannelMessage, ReactionAction},
    rename_channel::RenameChannel,
    send_channel_message::SendChannelMessage,
    share_with_channel::{ChannelShareEntityType, ShareWithChannel},
};
use crate::domain::{
    models::{
        AddParticipantsRequest, ChannelMetadata, ChannelType, CreateChannelRequest,
        CreateChannelResponse, CreateChannelType, GetOrCreateAction, GetOrCreateChannelResponse,
        GetOrCreateDmRequest, GetOrCreatePrivateRequest, PatchChannelRequest,
        ReferenceShareOutcome, ReferenceShareResult, ReferencedShareItem,
        RemoveParticipantsRequest, Sender,
    },
    ports::{ChannelMutationErr, ChannelService},
};
use ai_toolset::{
    AsyncTool, RequestContext, ServiceContext, schema::generate_validated_input_schema,
};
use bot_id::BotId;
use entity_access::domain::{
    models::{
        AccessError, AccessLevel, BotAccessScope, CallChannelInfo, EntityAccessReceipt,
        EntityPermission, EntityType, MemberParticipantRole, RequiredPermission, TeamRole,
        UserTeamInfo,
    },
    ports::{EntityAccessService, NoOpEntityAccessService},
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId, user_id::MacroUserIdStr};
use messages::domain::ports::MessageError;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use uuid::Uuid;

const TEST_USER_ID: &str = "macro|channel-owner@example.com";
/// A channel member other than the requesting user.
const OTHER_USER_ID: &str = "macro|someone-else@example.com";

type PostedSharedMessage = (
    EntityAccessReceipt<messages::domain::service::MessageWrite>,
    messages::domain::models::PostMessage,
);

type MessageWriteReceipt = EntityAccessReceipt<messages::domain::service::MessageWrite>;
type RecordedPatch = (
    MessageWriteReceipt,
    Uuid,
    messages::domain::ports::MessagePatch,
);
type RecordedReaction = (MessageWriteReceipt, Uuid, String, bool);

#[derive(Clone, Default)]
struct RecordingMessages {
    posts: Arc<Mutex<Vec<PostedSharedMessage>>>,
    /// Author of the message `get` returns; the requesting user when unset.
    stored_sender: Option<Sender>,
    /// The user a bot-authored stored message was posted for.
    stored_triggered_by: Option<&'static str>,
    patches: Arc<Mutex<Vec<RecordedPatch>>>,
    deletes: Arc<Mutex<Vec<(MessageWriteReceipt, Uuid)>>>,
    reacts: Arc<Mutex<Vec<RecordedReaction>>>,
    /// Error every mutation returns instead of succeeding.
    mutation_error: Option<fn() -> messages::domain::ports::MessageError>,
    /// Root messages every timeline read returns.
    timeline: Vec<messages::domain::models::MessageListItem>,
}

impl RecordingMessages {
    fn stored_message(
        &self,
        channel_id: &str,
        id: Uuid,
        reactions: Vec<messages::domain::models::CountedReaction>,
    ) -> messages::domain::models::Message {
        messages::domain::models::Message {
            kind: messages::domain::models::MessageKind::Message,
            id,
            parent: messages::domain::models::MessageParent::parse("channel", channel_id).unwrap(),
            thread_id: None,
            import_order: None,
            sender_id: self
                .stored_sender
                .clone()
                .unwrap_or_else(|| Sender::new_from_user(user_id())),
            guest_name: None,
            imported_author: None,
            bot_profile: None,
            mentions: vec![],
            triggered_via: None,
            triggered_by: self.stored_triggered_by.map(ToOwned::to_owned),
            content: "stored".to_string(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            edited_at: None,
            deleted_at: None,
            attachments: vec![],
            reactions,
        }
    }

    fn mutation_result(
        &self,
        access: &MessageWriteReceipt,
        id: Uuid,
        reactions: Vec<messages::domain::models::CountedReaction>,
    ) -> Result<messages::domain::models::Message, messages::domain::ports::MessageError> {
        match self.mutation_error {
            Some(error) => Err(error()),
            None => Ok(self.stored_message(&access.entity().entity_id, id, reactions)),
        }
    }
}

impl RecordingMessages {
    /// A message the tool actor bot posted for `user`.
    fn assistant_message_for(user: &'static str) -> Self {
        Self {
            stored_sender: Some(Sender::new_from_bot(bot_id::MACRO_AI_BOT_ID)),
            stored_triggered_by: Some(user),
            ..Self::default()
        }
    }

    /// The message service's edit rule for a channel member: the receipt's
    /// actor must be the stored sender.
    fn authorize_edit(&self, access: &MessageWriteReceipt, id: Uuid) -> bool {
        let actor = match access.auth() {
            entity_access::domain::models::EntityAccessAuth::Authenticated(user) => {
                user.as_ref().to_owned()
            }
            entity_access::domain::models::EntityAccessAuth::Bot(bot) => {
                bot.bot_id_str().as_ref().to_owned()
            }
            _ => return false,
        };
        actor
            == self
                .stored_message(&access.entity().entity_id, id, vec![])
                .sender_id
                .as_ref()
    }
}

fn is_bot_receipt(access: &MessageWriteReceipt) -> bool {
    matches!(
        access.auth(),
        entity_access::domain::models::EntityAccessAuth::Bot(_)
    )
}

#[async_trait::async_trait]
impl messages::domain::api::MessageCommands for RecordingMessages {
    async fn post_from_event(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageWrite>,
        _: Uuid,
        _: messages::domain::models::PostMessage,
    ) -> Result<messages::domain::models::Message, messages::domain::ports::MessageError> {
        unimplemented!("channel tools do not post broker events")
    }

    async fn post(
        &self,
        access: EntityAccessReceipt<messages::domain::service::MessageWrite>,
        input: messages::domain::models::PostMessage,
    ) -> Result<messages::domain::models::Message, messages::domain::ports::MessageError> {
        let parent =
            messages::domain::models::MessageParent::parse("channel", &access.entity().entity_id)
                .unwrap();
        let sender = match access.auth() {
            entity_access::domain::models::EntityAccessAuth::Bot(bot) => {
                Sender::new_from_bot(bot.bot_id())
            }
            _ => Sender::new_from_user(user_id()),
        };
        let message = messages::domain::models::Message {
            kind: messages::domain::models::MessageKind::Message,
            id: Uuid::new_v4(),
            parent,
            thread_id: input.thread_id,
            import_order: None,
            sender_id: sender,
            guest_name: None,
            imported_author: None,
            bot_profile: None,
            mentions: vec![],
            triggered_via: None,
            triggered_by: access
                .acting_user_id()
                .map(|user| user.as_ref().to_string()),
            content: input.content.clone(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            edited_at: None,
            deleted_at: None,
            attachments: vec![],
            reactions: vec![],
        };
        self.posts.lock().unwrap().push((access, input));
        Ok(message)
    }
    async fn patch(
        &self,
        access: EntityAccessReceipt<messages::domain::service::MessageWrite>,
        id: Uuid,
        patch: messages::domain::ports::MessagePatch,
    ) -> Result<messages::domain::models::Message, messages::domain::ports::MessageError> {
        if !self.authorize_edit(&access, id) {
            return Err(messages::domain::ports::MessageError::Forbidden);
        }
        let result = self.mutation_result(&access, id, vec![]);
        self.patches.lock().unwrap().push((access, id, patch));
        result
    }
    async fn delete(
        &self,
        access: EntityAccessReceipt<messages::domain::service::MessageWrite>,
        id: Uuid,
        _: Option<String>,
    ) -> Result<messages::domain::models::Message, messages::domain::ports::MessageError> {
        let result = self.mutation_result(&access, id, vec![]);
        self.deletes.lock().unwrap().push((access, id));
        result
    }
    async fn react(
        &self,
        access: EntityAccessReceipt<messages::domain::service::MessageWrite>,
        id: Uuid,
        emoji: String,
        add: bool,
        _: Option<String>,
    ) -> Result<messages::domain::models::Message, messages::domain::ports::MessageError> {
        let reactions = if add {
            vec![messages::domain::models::CountedReaction {
                emoji: emoji.clone(),
                users: vec![TEST_USER_ID.to_string()],
                names: None,
            }]
        } else {
            vec![]
        };
        let result = self.mutation_result(&access, id, reactions);
        self.reacts.lock().unwrap().push((access, id, emoji, add));
        result
    }
    async fn typing(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageWrite>,
        _: Option<Uuid>,
        _: bool,
        _: Option<String>,
    ) -> Result<(), messages::domain::ports::MessageError> {
        unimplemented!()
    }
    async fn patch_thread(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageWrite>,
        _: Uuid,
        _: messages::domain::models::ThreadPatch,
    ) -> Result<messages::domain::models::ThreadState, messages::domain::ports::MessageError> {
        unimplemented!()
    }
    async fn delete_thread(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageWrite>,
        _: Uuid,
        _: Option<String>,
    ) -> Result<messages::domain::models::ThreadState, messages::domain::ports::MessageError> {
        unimplemented!()
    }
}

#[async_trait::async_trait]
impl messages::domain::api::MessageReader for RecordingMessages {
    async fn channel_changes(
        &self,
        _: entity_access::domain::models::EntityAccessReceipt<
            messages::domain::service::MessageView,
        >,
        _: uuid::Uuid,
        _: i64,
    ) -> Result<messages::domain::changes::ChannelChanges, messages::domain::ports::MessageError>
    {
        unimplemented!()
    }
    async fn channel_seq(
        &self,
        _: entity_access::domain::models::EntityAccessReceipt<
            messages::domain::service::MessageView,
        >,
        _: uuid::Uuid,
    ) -> Result<i64, messages::domain::ports::MessageError> {
        unimplemented!()
    }

    async fn get(
        &self,
        access: EntityAccessReceipt<messages::domain::service::MessageView>,
        id: Uuid,
    ) -> Result<messages::domain::models::Message, messages::domain::ports::MessageError> {
        Ok(self.stored_message(&access.entity().entity_id, id, vec![]))
    }
    async fn get_thread(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageView>,
        _: Uuid,
    ) -> Result<messages::domain::models::MessageThread, messages::domain::ports::MessageError>
    {
        unimplemented!("read path unused by mutation tools")
    }
    async fn get_entry(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageView>,
        _: Uuid,
    ) -> Result<messages::domain::ports::MessageRead, messages::domain::ports::MessageError> {
        unimplemented!("read path unused by these tools")
    }
    async fn get_root(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageView>,
        _: Uuid,
    ) -> Result<messages::domain::ports::MessageTimelineEntry, messages::domain::ports::MessageError>
    {
        unimplemented!("read path unused by these tools")
    }
    async fn thread_page(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageView>,
        _: Uuid,
        _: messages::domain::ports::MessageThreadQuery,
    ) -> Result<messages::domain::ports::MessageThreadPage, messages::domain::ports::MessageError>
    {
        unimplemented!("read path unused by these tools")
    }
    async fn timeline(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageView>,
        _: messages::domain::ports::MessageTimelineQuery,
    ) -> Result<messages::domain::ports::MessagePage, messages::domain::ports::MessageError> {
        Ok(messages::domain::ports::MessagePage {
            items: self.timeline.clone(),
            next_cursor: None,
            previous_cursor: None,
        })
    }
    async fn timeline_entries(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageView>,
        _: messages::domain::ports::MessageTimelineQuery,
    ) -> Result<messages::domain::ports::MessageTimelinePage, messages::domain::ports::MessageError>
    {
        unimplemented!("read path unused by mutation tools")
    }
    async fn preceding(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageView>,
        _: Uuid,
        _: u16,
    ) -> Result<Vec<messages::domain::models::Message>, messages::domain::ports::MessageError> {
        unimplemented!("read path unused by mutation tools")
    }
    async fn resolve_legacy(
        &self,
        _: EntityAccessReceipt<messages::domain::service::MessageView>,
        _: i64,
        _: bool,
    ) -> Result<messages::domain::models::Message, messages::domain::ports::MessageError> {
        unimplemented!("read path unused by mutation tools")
    }
    async fn parent_of(
        &self,
        _: Uuid,
    ) -> Result<
        Option<messages::domain::models::MessageParent>,
        messages::domain::ports::MessageError,
    > {
        unimplemented!("read path unused by mutation tools")
    }
}

fn user_id() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(TEST_USER_ID.to_string()).expect("valid macro user id")
}

type CreatedChannelCall = (
    Sender,
    Option<MacroUserIdStr<'static>>,
    CreateChannelRequest,
);
type PatchChannelCall = (Sender, Uuid, PatchChannelRequest);
type AddParticipantsCall = (Sender, Uuid, AddParticipantsRequest);
type RemoveParticipantsCall = (Sender, Uuid, RemoveParticipantsRequest);

#[derive(Clone, Default)]
struct ToolTestChannelService {
    dms: Arc<Mutex<Vec<(Sender, GetOrCreateDmRequest)>>>,
    group_dms: Arc<Mutex<Vec<(Sender, GetOrCreatePrivateRequest)>>>,
    created: Arc<Mutex<Option<CreatedChannelCall>>>,
    created_id: Option<Uuid>,
    create_error: Option<String>,
    patches: Arc<Mutex<Vec<PatchChannelCall>>>,
    patch_error: Option<String>,
    adds: Arc<Mutex<Vec<AddParticipantsCall>>>,
    removes: Arc<Mutex<Vec<RemoveParticipantsCall>>>,
    metadata_name: Option<String>,
    shares: Arc<Mutex<Vec<(MacroUserIdStr<'static>, Uuid, Vec<ReferencedShareItem>)>>>,
    deny_share: bool,
    user_names: HashMap<MacroUserIdStr<'static>, String>,
    fail_user_names: bool,
}

impl ToolTestChannelService {
    fn record_created(
        &self,
        actor: Sender,
        on_behalf_of: Option<MacroUserIdStr<'static>>,
        req: CreateChannelRequest,
    ) -> Result<CreateChannelResponse, ChannelMutationErr> {
        if let Some(message) = &self.create_error {
            return Err(ChannelMutationErr::BadRequest(message.clone()));
        }
        *self.created.lock().expect("create lock") = Some((actor, on_behalf_of, req));
        Ok(CreateChannelResponse {
            id: self.created_id.unwrap_or_else(Uuid::new_v4).to_string(),
        })
    }
}

impl ChannelService for ToolTestChannelService {
    async fn get_or_create_dm(
        &self,
        actor: Sender,
        req: GetOrCreateDmRequest,
    ) -> Result<GetOrCreateChannelResponse, ChannelMutationErr> {
        self.dms.lock().expect("dm lock").push((actor, req));
        Ok(GetOrCreateChannelResponse {
            channel_id: self.created_id.unwrap_or_else(Uuid::new_v4).to_string(),
            action: GetOrCreateAction::Get,
        })
    }

    async fn get_or_create_private(
        &self,
        actor: Sender,
        req: GetOrCreatePrivateRequest,
    ) -> Result<GetOrCreateChannelResponse, ChannelMutationErr> {
        self.group_dms
            .lock()
            .expect("group dm lock")
            .push((actor, req));
        Ok(GetOrCreateChannelResponse {
            channel_id: self.created_id.unwrap_or_else(Uuid::new_v4).to_string(),
            action: GetOrCreateAction::Create,
        })
    }

    async fn set_channel_picture(
        &self,
        _access: crate::domain::ports::ChannelPictureAccess,
        _picture_id: Option<uuid::Uuid>,
    ) -> Result<(), crate::domain::ports::ChannelMutationErr> {
        unimplemented!("picture mutation is not used by this fixture")
    }

    async fn get_channel_attachments(
        &self,
        _channel_id: Uuid,
        _query: models_pagination::Query<Uuid, models_pagination::CreatedAt, ()>,
        _limit: u16,
        _attachment_type: Option<crate::domain::models::ChannelAttachmentType>,
    ) -> Result<
        crate::domain::ports::ChannelAttachmentsPage,
        crate::domain::ports::ChannelMessagesErr,
    > {
        unimplemented!("read path unused by mutation tools")
    }

    async fn get_channel_participants(
        &self,
        _channel_id: Uuid,
    ) -> Result<
        Vec<crate::domain::models::ChannelParticipant>,
        crate::domain::ports::ChannelMessagesErr,
    > {
        unimplemented!("read path unused by mutation tools")
    }

    async fn get_channel_metadata(
        &self,
        _channel_id: Uuid,
        _viewer_user_id: MacroUserIdStr<'static>,
    ) -> Result<ChannelMetadata, crate::domain::ports::ChannelMessagesErr> {
        Ok(ChannelMetadata {
            channel_type: ChannelType::Private,
            channel_name: self
                .metadata_name
                .clone()
                .unwrap_or_else(|| "Previous".to_string()),
            named: true,
        })
    }

    async fn get_user_display_names(
        &self,
        user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<HashMap<MacroUserIdStr<'static>, String>, crate::domain::ports::ChannelMessagesErr>
    {
        if self.fail_user_names {
            return Err(crate::domain::ports::ChannelMessagesErr::Repo(
                anyhow::anyhow!("names unavailable"),
            ));
        }
        Ok(user_ids
            .into_iter()
            .filter_map(|user_id| {
                let name = self.user_names.get(&user_id)?.clone();
                Some((user_id, name))
            })
            .collect())
    }

    async fn get_attachment_references(
        &self,
        _entity_type: String,
        _entity_id: String,
        _user_id: String,
    ) -> Result<
        Vec<crate::domain::models::AttachmentEntityReference>,
        crate::domain::ports::ChannelMessagesErr,
    > {
        unimplemented!("read path unused by mutation tools")
    }

    async fn create_channel(
        &self,
        actor: Sender,
        _actor_org_id: Option<i64>,
        req: CreateChannelRequest,
    ) -> Result<CreateChannelResponse, ChannelMutationErr> {
        let on_behalf_of = actor.as_user().cloned();
        self.record_created(actor, on_behalf_of, req)
    }

    async fn create_channel_on_behalf(
        &self,
        owner: MacroUserIdStr<'static>,
        actor: BotId,
        req: CreateChannelRequest,
    ) -> Result<CreateChannelResponse, ChannelMutationErr> {
        self.record_created(Sender::new_from_bot(actor), Some(owner), req)
    }

    async fn patch_channel(
        &self,
        access: EntityAccessReceipt<MemberParticipantRole>,
        req: PatchChannelRequest,
    ) -> Result<(), ChannelMutationErr> {
        if let Some(message) = &self.patch_error {
            return Err(ChannelMutationErr::BadRequest(message.clone()));
        }
        let actor = Sender::new_from_user(
            access
                .get_authenticated_user()
                .cloned()
                .expect("authenticated user"),
        );
        let channel_id = Uuid::parse_str(&access.entity().entity_id).expect("channel id");
        self.patches
            .lock()
            .expect("patch lock")
            .push((actor, channel_id, req));
        Ok(())
    }

    async fn add_participants(
        &self,
        actor: Sender,
        channel_id: Uuid,
        req: AddParticipantsRequest,
    ) -> Result<(), ChannelMutationErr> {
        self.adds
            .lock()
            .expect("add lock")
            .push((actor, channel_id, req));
        Ok(())
    }

    async fn remove_participants(
        &self,
        actor: Sender,
        channel_id: Uuid,
        req: RemoveParticipantsRequest,
    ) -> Result<(), ChannelMutationErr> {
        self.removes
            .lock()
            .expect("remove lock")
            .push((actor, channel_id, req));
        Ok(())
    }

    async fn share_referenced_items_with_channel(
        &self,
        actor: MacroUserIdStr<'static>,
        channel_id: Uuid,
        items: Vec<ReferencedShareItem>,
    ) -> Result<Vec<ReferenceShareResult>, ChannelMutationErr> {
        let results = items
            .iter()
            .map(|item| ReferenceShareResult {
                entity_id: item.entity_id().to_string(),
                entity_type: item.entity_type(),
                outcome: if self.deny_share {
                    ReferenceShareOutcome::NotPermitted
                } else {
                    ReferenceShareOutcome::Shared
                },
            })
            .collect();
        self.shares
            .lock()
            .expect("share lock")
            .push((actor, channel_id, items));
        Ok(results)
    }
}

#[derive(Clone, Copy)]
enum ReceiptFail {
    Unauthorized,
    NotFound,
}

#[derive(Clone)]
struct ToolTestAccessService {
    receipt_error: Option<ReceiptFail>,
    team: Option<UserTeamInfo>,
    receipt_calls: Arc<AtomicUsize>,
}

impl Default for ToolTestAccessService {
    fn default() -> Self {
        Self {
            receipt_error: None,
            team: None,
            receipt_calls: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl EntityAccessService for ToolTestAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        self.receipt_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.receipt_error {
            return Err(match error {
                ReceiptFail::Unauthorized => AccessError::Unauthorized,
                ReceiptFail::NotFound => AccessError::NotFound("missing"),
            });
        }
        Ok(EntityAccessReceipt::dangerously_assert_authenticated_user(
            user_id(),
            entity_id,
            entity_type,
        ))
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        bot_id: entity_access::domain::models::BotId,
        scope: BotAccessScope,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        self.receipt_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.receipt_error {
            return Err(match error {
                ReceiptFail::Unauthorized => AccessError::Unauthorized,
                ReceiptFail::NotFound => AccessError::NotFound("missing"),
            });
        }
        EntityAccessReceipt::try_new_bot(
            bot_id.into_storage_id(),
            (&scope).into(),
            entity_access::domain::models::Entity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            EntityPermission::ChannelRole {
                role: entity_access::domain::models::ParticipantRole::Member,
            },
        )
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        Err(AccessError::internal("test access failure"))
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        match self.receipt_error {
            Some(ReceiptFail::Unauthorized) => Err(AccessError::Unauthorized),
            Some(ReceiptFail::NotFound) => Err(AccessError::NotFound("missing")),
            None => Ok(required_level),
        }
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::internal("test access failure"))
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        Err(AccessError::internal("test access failure"))
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        Err(AccessError::internal("test access failure"))
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Err(AccessError::internal("test access failure"))
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Err(AccessError::internal("test access failure"))
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Err(AccessError::internal("test access failure"))
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        Ok(self.team)
    }
}

#[test]
fn read_channel_messages_schema_is_valid() {
    let result = generate_validated_input_schema::<ReadChannelMessages>();
    assert!(result.is_ok(), "{result:?}");
    let validated = result.unwrap();
    assert_eq!(validated.name, "ReadChannelMessages");
    assert!(
        validated
            .description
            .contains("Read a small structured window")
    );
}

#[test]
fn read_channel_message_context_schema_is_valid() {
    let result = generate_validated_input_schema::<ReadChannelMessageContext>();
    assert!(result.is_ok(), "{result:?}");
    let validated = result.unwrap();
    assert_eq!(validated.name, "ReadChannelMessageContext");
    assert!(
        validated
            .description
            .contains("Read the local channel and thread context")
    );
}

#[test]
fn read_channel_thread_schema_is_valid() {
    let result = generate_validated_input_schema::<ReadChannelThread>();
    assert!(result.is_ok(), "{result:?}");
    let validated = result.unwrap();
    assert_eq!(validated.name, "ReadChannelThread");
    assert!(validated.description.contains("Read"));
}

#[test]
fn create_channel_schema_is_valid() {
    let result = generate_validated_input_schema::<CreateChannel>();
    assert!(result.is_ok(), "{result:?}");
    let validated = result.unwrap();
    assert_eq!(validated.name, "CreateChannel");
    assert!(validated.description.contains("private or team"));
}

#[test]
fn rename_channel_schema_is_valid() {
    let result = generate_validated_input_schema::<RenameChannel>();
    assert!(result.is_ok(), "{result:?}");
    let validated = result.unwrap();
    assert_eq!(validated.name, "RenameChannel");
    assert!(validated.description.contains("participant"));
    assert!(!validated.description.to_lowercase().contains("admin"));
}

#[test]
fn share_with_channel_schema_is_valid() {
    let result = generate_validated_input_schema::<ShareWithChannel>();
    assert!(result.is_ok(), "{result:?}");
    let validated = result.unwrap();
    assert_eq!(validated.name, "ShareWithChannel");
    assert!(validated.description.contains("entity-access"));
    assert!(validated.description.contains("calendar_event"));
}

#[test]
fn share_with_channel_accepts_a_calendar_chip_alias() {
    let channel_id = Uuid::now_v7();
    let entity_id = Uuid::now_v7();
    let parsed: ShareWithChannel = serde_json::from_value(serde_json::json!({
        "channelId": channel_id,
        "entityId": entity_id,
        "entityType": "calendar",
    }))
    .expect("calendar alias");
    assert_eq!(parsed.entity_type, ChannelShareEntityType::CalendarEvent);
    assert_eq!(parsed.entity_id, entity_id.to_string());
}

#[tokio::test]
async fn share_with_channel_grants_the_item_for_a_member() {
    let channel_id = Uuid::now_v7();
    let entity_id = Uuid::now_v7();
    let service = ToolTestChannelService::default();
    let shares = service.shares.clone();
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        service,
        ToolTestAccessService::default(),
    );

    let response = ShareWithChannel {
        channel_id,
        entity_id: format!("  {entity_id}  "),
        entity_type: ChannelShareEntityType::CalendarEvent,
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect("member can share");

    assert_eq!(response.channel_id, channel_id);
    assert_eq!(response.entity_id, entity_id.to_string());
    assert_eq!(
        response.summary,
        "Shared with the current members of the channel."
    );
    let (actor, shared_channel, items) = shares.lock().expect("share lock").pop().expect("shared");
    assert_eq!(actor, user_id());
    assert_eq!(shared_channel, channel_id);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].entity_id(), entity_id.to_string());
    assert_eq!(
        items[0].entity_type(),
        crate::domain::models::ReferencedShareItemType::CalendarEvent
    );
}

#[tokio::test]
async fn share_with_channel_rejects_non_members() {
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        ToolTestChannelService::default(),
        ToolTestAccessService {
            receipt_error: Some(ReceiptFail::Unauthorized),
            ..ToolTestAccessService::default()
        },
    );

    let error = ShareWithChannel {
        channel_id: Uuid::now_v7(),
        entity_id: Uuid::now_v7().to_string(),
        entity_type: ChannelShareEntityType::Document,
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("non-member");

    assert_eq!(
        error.description,
        "user is not a member of the requested channel"
    );
}

#[tokio::test]
async fn share_with_channel_reports_when_the_user_cannot_share() {
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        ToolTestChannelService {
            deny_share: true,
            ..ToolTestChannelService::default()
        },
        ToolTestAccessService::default(),
    );

    let error = ShareWithChannel {
        channel_id: Uuid::now_v7(),
        entity_id: Uuid::now_v7().to_string(),
        entity_type: ChannelShareEntityType::CalendarEvent,
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("not permitted");

    assert!(error.description.contains("own calendar"));
}

#[test]
fn manage_channel_participants_schema_is_valid() {
    let result = generate_validated_input_schema::<ManageChannelParticipants>();
    assert!(result.is_ok(), "{result:?}");
    let validated = result.unwrap();
    assert_eq!(validated.name, "ManageChannelParticipants");
    assert!(validated.description.contains("Add or remove"));
}

#[test]
fn channel_name_trims_and_rejects_empty() {
    assert_eq!(channel_name("  Planning  ").expect("trimmed"), "Planning");
    assert_eq!(
        channel_name("   ").expect_err("empty").description,
        "channel name must not be empty"
    );
    assert!(
        channel_name(&"n".repeat(256))
            .expect_err("too long")
            .description
            .contains("255")
    );
}

#[test]
fn parse_participants_accepts_ids_and_emails_and_dedupes() {
    let parsed = parse_participants(&[
        "macro|ana@acme.com".to_string(),
        "bo@acme.com".to_string(),
        "  macro|ana@acme.com  ".to_string(),
    ])
    .expect("valid participants");
    assert_eq!(
        parsed
            .iter()
            .map(|id| id.as_ref().to_string())
            .collect::<Vec<_>>(),
        vec!["macro|ana@acme.com", "macro|bo@acme.com"]
    );
}

#[test]
fn parse_participants_reports_every_invalid_entry() {
    let error = parse_participants(&["not-an-id".to_string(), "".to_string()])
        .expect_err("invalid participants");
    assert!(error.description.contains("participants[0]"));
    assert!(error.description.contains("participants[1]"));
}

#[test]
fn mutation_errors_are_actionable_without_exposing_repository_details() {
    let missing = channel_mutation_error(
        "rename the channel",
        ChannelMutationErr::NotFound("channel not found".to_string()),
    );
    assert_eq!(missing.description, "channel not found");

    let repository = channel_mutation_error(
        "rename the channel",
        ChannelMutationErr::Repo(anyhow::anyhow!("database password leaked")),
    );
    assert_eq!(repository.description, "failed to rename the channel");
}

#[test]
fn contended_message_mutation_has_retry_guidance_and_retains_the_internal_cause() {
    let error = message_mutation_error("edit the message")(MessageError::Contended(
        rootcause::report!("private database detail"),
    ));

    assert_eq!(error.description, "conversation is busy; retry the request");
    let Some(MessageError::Contended(cause)) = error.internal_error.downcast_ref::<MessageError>()
    else {
        panic!("expected the typed contention cause");
    };
    assert!(cause.to_string().contains("private database detail"));
}

#[tokio::test]
async fn create_private_channel_does_not_resolve_a_team() {
    let channel_id = Uuid::new_v4();
    let service = ToolTestChannelService {
        created_id: Some(channel_id),
        ..ToolTestChannelService::default()
    };
    let created = service.created.clone();
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        service,
        NoOpEntityAccessService,
    );

    let response = CreateChannel {
        name: "  Planning  ".to_string(),
        channel_type: NewChannelType::Private,
        participants: vec!["bo@acme.com".to_string()],
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect("private create does not need entity access");

    assert_eq!(response.channel_id, channel_id);
    assert_eq!(response.name, "Planning");
    assert_eq!(response.channel_type, NewChannelType::Private);
    assert_eq!(response.participants, vec!["macro|bo@acme.com"]);
    let (actor, on_behalf_of, req) = created
        .lock()
        .expect("create lock")
        .clone()
        .expect("called");
    assert_eq!(
        actor.as_bot().map(|id| id.bot_id()),
        Some(bot_id::MACRO_AI_BOT_ID)
    );
    assert_eq!(on_behalf_of.as_ref(), Some(&user_id()));
    assert_eq!(req.channel_type, CreateChannelType::Private);
    assert_eq!(req.team_id, None);
    assert!(!req.auto_join_team);
    assert_eq!(req.name.as_deref(), Some("Planning"));
}

#[tokio::test]
async fn create_team_channel_injects_the_caller_when_participants_are_empty() {
    let team_id = Uuid::new_v4();
    let service = ToolTestChannelService::default();
    let created = service.created.clone();
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        service,
        ToolTestAccessService {
            team: Some(UserTeamInfo {
                team_id,
                role: TeamRole::Member,
            }),
            ..ToolTestAccessService::default()
        },
    );

    let response = CreateChannel {
        name: "Team Sync".to_string(),
        channel_type: NewChannelType::Team,
        participants: Vec::new(),
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect("team create injects the caller");

    assert_eq!(response.participants, vec![TEST_USER_ID]);
    let (actor, on_behalf_of, req) = created
        .lock()
        .expect("create lock")
        .clone()
        .expect("called");
    assert_eq!(
        actor.as_bot().map(|id| id.bot_id()),
        Some(bot_id::MACRO_AI_BOT_ID)
    );
    assert_eq!(on_behalf_of.as_ref(), Some(&user_id()));
    assert_eq!(req.channel_type, CreateChannelType::Team);
    assert_eq!(req.team_id, Some(team_id));
    assert!(req.participants.contains(&user_id()));
}

#[tokio::test]
async fn create_private_channel_uses_the_context_actor_for_the_user() {
    let default_service = ToolTestChannelService::default();
    let default_created = default_service.created.clone();
    let custom_service = ToolTestChannelService::default();
    let custom_created = custom_service.created.clone();

    let tool = CreateChannel {
        name: "Planning".to_string(),
        channel_type: NewChannelType::Private,
        participants: Vec::new(),
    };

    tool.call(
        ServiceContext(ChannelToolContext::new(
            Arc::new(RecordingMessages::default()),
            default_service,
            NoOpEntityAccessService,
        )),
        RequestContext::new(user_id()),
    )
    .await
    .expect("default actor can create");
    tool.call(
        ServiceContext(
            ChannelToolContext::new(
                Arc::new(RecordingMessages::default()),
                custom_service,
                NoOpEntityAccessService,
            )
            .with_actor(BotId::TEST_A),
        ),
        RequestContext::new(user_id()),
    )
    .await
    .expect("custom actor can create");

    let (default_actor, default_on_behalf_of, _) = default_created
        .lock()
        .expect("create lock")
        .clone()
        .expect("called");
    let (custom_actor, custom_on_behalf_of, _) = custom_created
        .lock()
        .expect("create lock")
        .clone()
        .expect("called");
    assert_eq!(
        default_actor.as_bot().map(|id| id.bot_id()),
        Some(bot_id::MACRO_AI_BOT_ID)
    );
    assert_eq!(default_on_behalf_of.as_ref(), Some(&user_id()));
    assert_eq!(
        custom_actor.as_bot().map(|id| id.bot_id()),
        Some(BotId::TEST_A)
    );
    assert_eq!(custom_on_behalf_of.as_ref(), Some(&user_id()));
}

#[tokio::test]
async fn create_team_channel_fails_when_the_user_has_no_team() {
    let service = ToolTestChannelService::default();
    let created = service.created.clone();
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        service,
        ToolTestAccessService::default(),
    );

    let error = CreateChannel {
        name: "Team Sync".to_string(),
        channel_type: NewChannelType::Team,
        participants: Vec::new(),
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("team create without a team");

    assert!(error.description.contains("not a member of a team"));
    assert!(created.lock().expect("create lock").is_none());
}

#[tokio::test]
async fn create_channel_rejects_an_empty_name() {
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        ToolTestChannelService::default(),
        NoOpEntityAccessService,
    );

    let error = CreateChannel {
        name: "   ".to_string(),
        channel_type: NewChannelType::Private,
        participants: Vec::new(),
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("empty name");

    assert_eq!(error.description, "channel name must not be empty");
}

#[tokio::test]
async fn create_channel_surfaces_domain_errors() {
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        ToolTestChannelService {
            create_error: Some("participants must be a non-empty list of 'macro|<email>'".into()),
            ..ToolTestChannelService::default()
        },
        NoOpEntityAccessService,
    );

    let error = CreateChannel {
        name: "Planning".to_string(),
        channel_type: NewChannelType::Private,
        participants: Vec::new(),
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("domain error");

    assert!(
        error
            .description
            .contains("participants must be a non-empty list")
    );
}

#[tokio::test]
async fn rename_channel_requires_member_and_patches_only_the_name() {
    let channel_id = Uuid::new_v4();
    let service = ToolTestChannelService {
        metadata_name: Some("Old Name".to_string()),
        ..ToolTestChannelService::default()
    };
    let patches = service.patches.clone();
    let access = ToolTestAccessService::default();
    let receipt_calls = access.receipt_calls.clone();
    let context = ChannelToolContext::new(Arc::new(RecordingMessages::default()), service, access);

    let response = RenameChannel {
        channel_id,
        name: "  New Name  ".to_string(),
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect("member can rename");

    assert_eq!(response.name, "New Name");
    assert_eq!(response.previous_name.as_deref(), Some("Old Name"));
    assert_eq!(receipt_calls.load(Ordering::SeqCst), 1);
    let (actor, patched_id, req) = patches.lock().expect("patch lock").pop().expect("patched");
    assert_eq!(actor.as_user(), Some(&user_id()));
    assert_eq!(patched_id, channel_id);
    assert_eq!(req.channel_name.as_deref(), Some("New Name"));
    assert_eq!(req.convert_to_team_channel, None);
    assert_eq!(req.auto_join_team, None);
}

#[tokio::test]
async fn rename_channel_rejects_non_members() {
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        ToolTestChannelService::default(),
        ToolTestAccessService {
            receipt_error: Some(ReceiptFail::Unauthorized),
            ..ToolTestAccessService::default()
        },
    );

    let error = RenameChannel {
        channel_id: Uuid::new_v4(),
        name: "New Name".to_string(),
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("non-member");

    assert_eq!(
        error.description,
        "you must be a member of the channel to rename it"
    );
}

#[tokio::test]
async fn rename_channel_surfaces_dm_rename_rejection() {
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        ToolTestChannelService {
            patch_error: Some("cannot change channel_name for direct message channels".into()),
            ..ToolTestChannelService::default()
        },
        ToolTestAccessService::default(),
    );

    let error = RenameChannel {
        channel_id: Uuid::new_v4(),
        name: "Nope".to_string(),
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("dm rename");

    assert_eq!(
        error.description,
        "cannot change channel_name for direct message channels"
    );
}

#[tokio::test]
async fn send_channel_message_posts_as_the_context_actor_for_the_user() {
    let channel_id = Uuid::new_v4();
    let messages = RecordingMessages::default();
    let posts = messages.posts.clone();

    let tool = SendChannelMessage {
        content: "hello".to_string(),
        channel_id,
        thread_id: None,
        attachments: vec![],
        silent: false,
    };

    tool.call(
        ServiceContext(ChannelToolContext::new(
            Arc::new(messages.clone()),
            ToolTestChannelService::default(),
            ToolTestAccessService::default(),
        )),
        RequestContext::new(user_id()),
    )
    .await
    .expect("member can post");
    tool.call(
        ServiceContext(
            ChannelToolContext::new(
                Arc::new(messages),
                ToolTestChannelService::default(),
                ToolTestAccessService::default(),
            )
            .with_actor(BotId::TEST_A),
        ),
        RequestContext::new(user_id()),
    )
    .await
    .expect("member can post");

    let posts = posts.lock().expect("post lock");
    let [(default_access, default_input), (custom_access, _)] = posts.as_slice() else {
        panic!("expected two posts, got {}", posts.len());
    };
    let bot_of =
        |access: &EntityAccessReceipt<messages::domain::service::MessageWrite>| match access.auth()
        {
            entity_access::domain::models::EntityAccessAuth::Bot(bot) => Some(bot.bot_id()),
            _ => None,
        };
    assert_eq!(bot_of(default_access), Some(bot_id::MACRO_AI_BOT_ID));
    assert_eq!(default_access.entity().entity_id, channel_id.to_string());
    assert_eq!(
        default_access.acting_user_id().map(|user| user.as_ref()),
        Some(TEST_USER_ID)
    );
    assert_eq!(
        default_input.attribution,
        messages::domain::models::MessageAttribution::ActingUser
    );
    assert_eq!(default_input.content, "hello");
    assert_eq!(
        default_input.notification_policy,
        messages::domain::models::PostMessageNotificationPolicy::Default
    );
    assert_eq!(bot_of(custom_access), Some(BotId::TEST_A));
}

#[tokio::test]
async fn send_channel_message_silent_posts_without_notifying() {
    let messages = RecordingMessages::default();
    let posts = messages.posts.clone();
    let tool: SendChannelMessage = serde_json::from_value(serde_json::json!({
        "content": "nightly sync done",
        "channel_id": Uuid::new_v4(),
        "silent": true,
    }))
    .expect("silent deserializes");

    tool.call(
        ServiceContext(ChannelToolContext::new(
            Arc::new(messages),
            ToolTestChannelService::default(),
            ToolTestAccessService::default(),
        )),
        RequestContext::new(user_id()),
    )
    .await
    .expect("member can post");

    let posts = posts.lock().expect("post lock");
    let [(_, input)] = posts.as_slice() else {
        panic!("expected one post, got {}", posts.len());
    };
    assert_eq!(
        input.notification_policy,
        messages::domain::models::PostMessageNotificationPolicy::Silent
    );
}

#[tokio::test]
async fn send_channel_message_maps_attachments_to_message_references() {
    let video_id = Uuid::new_v4().to_string();
    let document_id = Uuid::new_v4().to_string();
    let messages = RecordingMessages::default();
    let posts = messages.posts.clone();
    let tool: SendChannelMessage = serde_json::from_value(serde_json::json!({
        "content": "",
        "channel_id": Uuid::new_v4(),
        "attachments": [
            { "id": video_id, "kind": "video", "width": 1920, "height": 1080 },
            { "id": format!(" {document_id} "), "kind": "document", "width": 10, "height": 10 },
        ],
    }))
    .expect("attachments deserialize");

    tool.call(
        ServiceContext(ChannelToolContext::new(
            Arc::new(messages),
            ToolTestChannelService::default(),
            ToolTestAccessService::default(),
        )),
        RequestContext::new(user_id()),
    )
    .await
    .expect("member can post attachments");

    let posts = posts.lock().expect("post lock");
    let [(_, input)] = posts.as_slice() else {
        panic!("expected one post, got {}", posts.len());
    };
    assert_eq!(
        input.attachments,
        vec![
            messages::domain::models::NewAttachment {
                entity_type: "static/video".to_string(),
                entity_id: video_id,
                width: Some(1920),
                height: Some(1080),
            },
            messages::domain::models::NewAttachment {
                entity_type: "document".to_string(),
                entity_id: document_id,
                width: None,
                height: None,
            },
        ]
    );
}

#[test]
fn send_channel_message_without_attachments_still_deserializes() {
    let tool: SendChannelMessage = serde_json::from_value(serde_json::json!({
        "content": "hello",
        "channel_id": Uuid::new_v4(),
    }))
    .expect("attachments are optional");
    assert!(tool.attachments.is_empty());
}

#[test]
fn send_channel_message_schema_is_valid() {
    generate_validated_input_schema::<SendChannelMessage>().expect("valid schema");
}

#[test]
fn create_channel_media_upload_schema_is_valid() {
    generate_validated_input_schema::<super::CreateChannelMediaUpload>().expect("valid schema");
}

#[tokio::test]
async fn manage_participants_adds_canonical_ids() {
    let channel_id = Uuid::new_v4();
    let service = ToolTestChannelService::default();
    let adds = service.adds.clone();
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        service,
        ToolTestAccessService::default(),
    );

    let response = ManageChannelParticipants {
        channel_id,
        action: ParticipantAction::Add,
        participants: vec!["bo@acme.com".to_string()],
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect("member can add");

    assert_eq!(response.action, ParticipantAction::Add);
    assert_eq!(response.participants, vec!["macro|bo@acme.com"]);
    let (actor, added_id, req) = adds.lock().expect("add lock").pop().expect("added");
    assert_eq!(actor.as_user(), Some(&user_id()));
    assert_eq!(added_id, channel_id);
    assert!(
        req.participants
            .contains(&MacroUserIdStr::try_from_email("bo@acme.com").expect("email"))
    );
}

#[tokio::test]
async fn manage_participants_canonicalizes_remove_ids() {
    let channel_id = Uuid::new_v4();
    let service = ToolTestChannelService::default();
    let removes = service.removes.clone();
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        service,
        ToolTestAccessService::default(),
    );

    ManageChannelParticipants {
        channel_id,
        action: ParticipantAction::Remove,
        participants: vec!["bo@acme.com".to_string()],
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect("member can remove");

    let (_, _, req) = removes.lock().expect("remove lock").pop().expect("removed");
    assert_eq!(req.participants, vec!["macro|bo@acme.com"]);
}

#[tokio::test]
async fn manage_participants_rejects_an_empty_list_before_the_service() {
    let service = ToolTestChannelService::default();
    let adds = service.adds.clone();
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        service,
        ToolTestAccessService::default(),
    );

    let error = ManageChannelParticipants {
        channel_id: Uuid::new_v4(),
        action: ParticipantAction::Add,
        participants: Vec::new(),
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("empty list");

    assert!(error.description.contains("must not be empty"));
    assert!(adds.lock().expect("add lock").is_empty());
}

#[tokio::test]
async fn manage_participants_requires_membership() {
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        ToolTestChannelService::default(),
        NoOpEntityAccessService,
    );

    let error = ManageChannelParticipants {
        channel_id: Uuid::new_v4(),
        action: ParticipantAction::Add,
        participants: vec!["bo@acme.com".to_string()],
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("NoOp rejects membership");

    assert_eq!(error.description, "failed to verify channel membership");
}

#[tokio::test]
async fn manage_participants_distinguishes_missing_channels() {
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        ToolTestChannelService::default(),
        ToolTestAccessService {
            receipt_error: Some(ReceiptFail::NotFound),
            ..ToolTestAccessService::default()
        },
    );

    let error = ManageChannelParticipants {
        channel_id: Uuid::new_v4(),
        action: ParticipantAction::Remove,
        participants: vec!["bo@acme.com".to_string()],
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("missing channel");

    assert_eq!(error.description, "channel not found");
}

fn message_tool_context(messages: RecordingMessages) -> ServiceContext<ToolChannelContext> {
    ServiceContext(ChannelToolContext::new(
        Arc::new(messages),
        ToolTestChannelService::default(),
        ToolTestAccessService::default(),
    ))
}

type ToolChannelContext = ChannelToolContext<ToolTestChannelService, ToolTestAccessService>;

#[test]
fn message_mutation_schemas_are_valid() {
    for (name, result) in [
        (
            "EditChannelMessage",
            generate_validated_input_schema::<EditChannelMessage>(),
        ),
        (
            "DeleteChannelMessage",
            generate_validated_input_schema::<DeleteChannelMessage>(),
        ),
        (
            "ReactToChannelMessage",
            generate_validated_input_schema::<ReactToChannelMessage>(),
        ),
        (
            "OpenDirectMessage",
            generate_validated_input_schema::<OpenDirectMessage>(),
        ),
    ] {
        let validated = result.unwrap_or_else(|error| panic!("{name}: {error:?}"));
        assert_eq!(validated.name, name);
    }
}

#[tokio::test]
async fn edit_channel_message_edits_the_users_own_message_as_the_user() {
    let channel_id = Uuid::new_v4();
    let message_id = Uuid::new_v4();
    let messages = RecordingMessages::default();
    let patches = messages.patches.clone();

    EditChannelMessage {
        channel_id,
        message_id,
        content: "fixed typo".to_string(),
    }
    .call(
        message_tool_context(messages),
        RequestContext::new(user_id()),
    )
    .await
    .expect("author can edit");

    let patches = patches.lock().unwrap();
    let [(access, id, patch)] = patches.as_slice() else {
        panic!("expected one patch, got {}", patches.len());
    };
    assert!(!is_bot_receipt(access));
    assert_eq!(access.entity().entity_id, channel_id.to_string());
    assert_eq!(*id, message_id);
    assert_eq!(patch.content.as_deref(), Some("fixed typo"));
    assert!(patch.mentions.is_none(), "edits keep the stored mentions");
}

#[tokio::test]
async fn edit_channel_message_edits_the_assistants_message_for_the_user_as_the_bot() {
    let messages = RecordingMessages::assistant_message_for(TEST_USER_ID);
    let patches = messages.patches.clone();

    EditChannelMessage {
        channel_id: Uuid::new_v4(),
        message_id: Uuid::new_v4(),
        content: "corrected".to_string(),
    }
    .call(
        message_tool_context(messages),
        RequestContext::new(user_id()),
    )
    .await
    .expect("the assistant can edit its own message");

    let patches = patches.lock().unwrap();
    assert!(is_bot_receipt(&patches[0].0));
}

#[tokio::test]
async fn edit_channel_message_cannot_rewrite_the_assistants_message_for_another_user() {
    let messages = RecordingMessages::assistant_message_for(OTHER_USER_ID);
    let patches = messages.patches.clone();

    let error = EditChannelMessage {
        channel_id: Uuid::new_v4(),
        message_id: Uuid::new_v4(),
        content: "rewritten".to_string(),
    }
    .call(
        message_tool_context(messages),
        RequestContext::new(user_id()),
    )
    .await
    .expect_err("the assistant's message for another user is not the caller's to edit");

    assert!(
        error.description.contains("author"),
        "{}",
        error.description
    );
    assert!(patches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn delete_channel_message_deletes_the_assistants_message_for_another_user_as_the_user() {
    let messages = RecordingMessages::assistant_message_for(OTHER_USER_ID);
    let deletes = messages.deletes.clone();

    DeleteChannelMessage {
        channel_id: Uuid::new_v4(),
        message_id: Uuid::new_v4(),
    }
    .call(
        message_tool_context(messages),
        RequestContext::new(user_id()),
    )
    .await
    .expect("a member may delete a bot message in a channel, as in the app");

    assert!(!is_bot_receipt(&deletes.lock().unwrap()[0].0));
}

#[tokio::test]
async fn edit_channel_message_rejects_empty_content_before_any_access_check() {
    let messages = RecordingMessages::default();
    let patches = messages.patches.clone();

    let error = EditChannelMessage {
        channel_id: Uuid::new_v4(),
        message_id: Uuid::new_v4(),
        content: "   ".to_string(),
    }
    .call(
        message_tool_context(messages),
        RequestContext::new(user_id()),
    )
    .await
    .expect_err("empty edits are refused");

    assert!(error.description.contains("DeleteChannelMessage"));
    assert!(patches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn edit_channel_message_explains_a_forbidden_edit() {
    let messages = RecordingMessages {
        stored_sender: Some(Sender::new_from_user(
            MacroUserIdStr::try_from(OTHER_USER_ID.to_string()).unwrap(),
        )),
        mutation_error: Some(|| messages::domain::ports::MessageError::Forbidden),
        ..RecordingMessages::default()
    };

    let error = EditChannelMessage {
        channel_id: Uuid::new_v4(),
        message_id: Uuid::new_v4(),
        content: "rewrite".to_string(),
    }
    .call(
        message_tool_context(messages),
        RequestContext::new(user_id()),
    )
    .await
    .expect_err("only the author can edit");

    assert!(
        error.description.contains("author"),
        "{}",
        error.description
    );
}

#[tokio::test]
async fn delete_channel_message_deletes_as_the_author() {
    let channel_id = Uuid::new_v4();
    let message_id = Uuid::new_v4();
    let messages = RecordingMessages::default();
    let deletes = messages.deletes.clone();

    DeleteChannelMessage {
        channel_id,
        message_id,
    }
    .call(
        message_tool_context(messages),
        RequestContext::new(user_id()),
    )
    .await
    .expect("author can delete");

    let deletes = deletes.lock().unwrap();
    let [(access, id)] = deletes.as_slice() else {
        panic!("expected one delete, got {}", deletes.len());
    };
    assert!(!is_bot_receipt(access));
    assert_eq!(*id, message_id);
}

#[tokio::test]
async fn delete_channel_message_requires_membership() {
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        ToolTestChannelService::default(),
        ToolTestAccessService {
            receipt_error: Some(ReceiptFail::Unauthorized),
            ..ToolTestAccessService::default()
        },
    );

    let error = DeleteChannelMessage {
        channel_id: Uuid::new_v4(),
        message_id: Uuid::new_v4(),
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect_err("non-members cannot delete");

    assert!(error.description.contains("not a member"));
}

#[tokio::test]
async fn react_to_channel_message_reacts_as_the_user() {
    let message_id = Uuid::new_v4();
    let messages = RecordingMessages {
        stored_sender: Some(Sender::new_from_bot(bot_id::MACRO_AI_BOT_ID)),
        ..RecordingMessages::default()
    };
    let reacts = messages.reacts.clone();

    let response = ReactToChannelMessage {
        channel_id: Uuid::new_v4(),
        message_id,
        emoji: " 👍 ".to_string(),
        action: ReactionAction::Add,
    }
    .call(
        message_tool_context(messages),
        RequestContext::new(user_id()),
    )
    .await
    .expect("members can react");

    assert_eq!(response.emoji, "👍");
    assert_eq!(response.count, 1);
    let reacts = reacts.lock().unwrap();
    let [(access, id, emoji, add)] = reacts.as_slice() else {
        panic!("expected one reaction, got {}", reacts.len());
    };
    assert!(!is_bot_receipt(access), "reactions belong to the user");
    assert_eq!(*id, message_id);
    assert_eq!(emoji, "👍");
    assert!(*add);
}

#[tokio::test]
async fn react_to_channel_message_removes_a_reaction() {
    let messages = RecordingMessages::default();
    let reacts = messages.reacts.clone();

    let response = ReactToChannelMessage {
        channel_id: Uuid::new_v4(),
        message_id: Uuid::new_v4(),
        emoji: "🎉".to_string(),
        action: ReactionAction::Remove,
    }
    .call(
        message_tool_context(messages),
        RequestContext::new(user_id()),
    )
    .await
    .expect("members can remove their reaction");

    assert_eq!(response.count, 0);
    assert!(!reacts.lock().unwrap()[0].3);
}

#[tokio::test]
async fn react_to_channel_message_rejects_shortcodes() {
    let messages = RecordingMessages::default();
    let reacts = messages.reacts.clone();

    let error = ReactToChannelMessage {
        channel_id: Uuid::new_v4(),
        message_id: Uuid::new_v4(),
        emoji: ":thumbsup:".to_string(),
        action: ReactionAction::Add,
    }
    .call(
        message_tool_context(messages),
        RequestContext::new(user_id()),
    )
    .await
    .expect_err("shortcodes are not emoji");

    assert!(error.description.contains("shortcode"));
    assert!(reacts.lock().unwrap().is_empty());
}

#[test]
fn react_to_channel_message_defaults_to_adding() {
    let tool: ReactToChannelMessage = serde_json::from_value(serde_json::json!({
        "channelId": Uuid::nil(),
        "messageId": Uuid::nil(),
        "emoji": "👍",
    }))
    .expect("valid input");
    assert_eq!(tool.action, ReactionAction::Add);
}

#[tokio::test]
async fn open_direct_message_opens_a_one_to_one_dm_as_the_user() {
    let channel_id = Uuid::new_v4();
    let service = ToolTestChannelService {
        created_id: Some(channel_id),
        ..ToolTestChannelService::default()
    };
    let dms = service.dms.clone();
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        service,
        ToolTestAccessService::default(),
    );

    let response = OpenDirectMessage {
        participants: vec!["Teammate@Example.com".to_string(), TEST_USER_ID.to_string()],
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect("dm opens");

    assert_eq!(response.channel_id, channel_id);
    assert!(!response.created);
    assert_eq!(response.participants, vec!["macro|teammate@example.com"]);
    let dms = dms.lock().unwrap();
    let [(actor, request)] = dms.as_slice() else {
        panic!("expected one dm, got {}", dms.len());
    };
    assert_eq!(actor.as_user(), Some(&user_id()));
    assert_eq!(
        request.recipient_id.as_user().map(|id| id.as_ref()),
        Some("macro|teammate@example.com"),
    );
}

#[tokio::test]
async fn open_direct_message_opens_a_group_dm_for_several_people() {
    let service = ToolTestChannelService::default();
    let group_dms = service.group_dms.clone();
    let dms = service.dms.clone();
    let context = ChannelToolContext::new(
        Arc::new(RecordingMessages::default()),
        service,
        ToolTestAccessService::default(),
    );

    let response = OpenDirectMessage {
        participants: vec!["a@example.com".to_string(), "b@example.com".to_string()],
    }
    .call(ServiceContext(context), RequestContext::new(user_id()))
    .await
    .expect("group dm opens");

    assert!(response.created);
    assert!(dms.lock().unwrap().is_empty());
    let group_dms = group_dms.lock().unwrap();
    assert_eq!(group_dms[0].1.recipients.len(), 2);
}

#[tokio::test]
async fn open_direct_message_needs_someone_besides_the_user() {
    let error = OpenDirectMessage {
        participants: vec![TEST_USER_ID.to_string()],
    }
    .call(
        message_tool_context(RecordingMessages::default()),
        RequestContext::new(user_id()),
    )
    .await
    .expect_err("a dm with only the user is refused");

    assert!(error.description.contains("other than the user"));
}

fn channel_message(
    channel_id: Uuid,
    sender: Sender,
    preview: Vec<messages::domain::models::Message>,
) -> messages::domain::models::MessageListItem {
    let message = RecordingMessages::default().stored_message(
        &channel_id.to_string(),
        Uuid::now_v7(),
        vec![],
    );
    let message = messages::domain::models::Message {
        sender_id: sender,
        ..message
    };
    messages::domain::models::MessageListItem {
        state: messages::domain::models::ThreadState {
            root_id: message.id,
            user_id: message.sender_id.as_ref().into(),
            created_at: message.created_at,
            updated_at: message.created_at,
            resolved: false,
            deleted_at: None,
            anchor: None,
        },
        thread: messages::domain::models::MessageThreadPreview {
            reply_count: preview.len() as i64,
            latest_reply_at: None,
            preview,
        },
        message,
    }
}

fn person(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).expect("valid macro user id")
}

fn read_latest(channel_id: Uuid) -> ReadChannelMessages {
    serde_json::from_value(serde_json::json!({
        "channelId": channel_id,
        "windowType": "latest",
    }))
    .expect("valid read")
}

#[tokio::test]
async fn read_channel_messages_names_each_sender_as_the_app_does() {
    let channel_id = Uuid::now_v7();
    let mut reply = RecordingMessages::default().stored_message(
        &channel_id.to_string(),
        Uuid::now_v7(),
        vec![],
    );
    reply.sender_id = Sender::new_from_user(person("gab@macro.com"));
    let mut bot_message = channel_message(
        channel_id,
        Sender::new_from_bot(bot_id::MACRO_AI_BOT_ID),
        vec![],
    );
    bot_message.message.bot_profile = Some(messages::domain::models::BotSenderProfile {
        name: "Release bot".to_string(),
        avatar_url: None,
    });
    // Newest first, as the timeline returns roots.
    let messages = RecordingMessages {
        timeline: vec![
            bot_message,
            channel_message(
                channel_id,
                Sender::new_from_user(person("no-name@macro.com")),
                vec![],
            ),
            channel_message(
                channel_id,
                Sender::new_from_user(person("gab@macro.com")),
                vec![reply],
            ),
        ],
        ..Default::default()
    };
    let service = ToolTestChannelService {
        user_names: HashMap::from([(person("gab@macro.com"), "Pine Martin".to_string())]),
        ..Default::default()
    };
    let context = ChannelToolContext::new(
        Arc::new(messages),
        service,
        ToolTestAccessService::default(),
    );

    let response = read_latest(channel_id)
        .call(ServiceContext(context), RequestContext::new(user_id()))
        .await
        .expect("read");

    let json = serde_json::to_value(&response).expect("serializable");
    let named = &json["messages"][0];
    assert_eq!(named["senderId"], "macro|gab@macro.com");
    assert_eq!(named["senderName"], "Pine Martin");
    assert_eq!(
        named["thread"]["preview"][0]["senderName"], "Pine Martin",
        "a preview reply names its sender too"
    );
    let unnamed = &json["messages"][1];
    assert_eq!(unnamed["senderId"], "macro|no-name@macro.com");
    assert!(
        unnamed.get("senderName").is_none(),
        "a person without a profile name is known by the id alone"
    );
    assert_eq!(json["messages"][2]["senderName"], "Release bot");
}

#[tokio::test]
async fn read_channel_messages_reads_without_names_when_the_lookup_fails() {
    let channel_id = Uuid::now_v7();
    let messages = RecordingMessages {
        timeline: vec![channel_message(
            channel_id,
            Sender::new_from_user(person("gab@macro.com")),
            vec![],
        )],
        ..Default::default()
    };
    let service = ToolTestChannelService {
        user_names: HashMap::from([(person("gab@macro.com"), "Pine Martin".to_string())]),
        fail_user_names: true,
        ..Default::default()
    };
    let context = ChannelToolContext::new(
        Arc::new(messages),
        service,
        ToolTestAccessService::default(),
    );

    let response = read_latest(channel_id)
        .call(ServiceContext(context), RequestContext::new(user_id()))
        .await
        .expect("a failed name lookup does not fail the read");

    assert_eq!(response.messages.len(), 1);
    assert_eq!(response.messages[0].sender_name, None);
}

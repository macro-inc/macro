use crate::{
    dm::{DmPair, EnsureDms, EnsureDmsSummary},
    events::ChannelEvent,
    models::{
        Activity, ActivityType, AddParticipantsRequest, AttachmentEntityReference,
        ChannelAttachmentType, ChannelJoinCodeResponse, ChannelMetadata, ChannelParticipant,
        ChannelPreview, ChannelPreviewData, ChannelType, CreateChannelType,
        CreateEntityMentionOptions, EntityMention, EntityMentionInsert, GetOrCreateAction,
        GetOrCreateChannelResponse, GetOrCreateDmRequest, GetOrCreatePrivateRequest,
        ParticipantRole, PatchChannelRequest, ReferenceShareResult, ReferencedShareItem,
        RemoveParticipantsRequest, Sender, WithChannelId,
    },
    ports::{
        ChannelAttachmentsPage, ChannelEventDispatcher, ChannelMessagesErr, ChannelMutationErr,
        ChannelPictureAccess, ChannelPictureFile, ChannelPictureFiles,
        ChannelReferenceSharePermissions, ChannelRepo, ChannelService, CommentParentAccess,
    },
};
use bot_id::{BotId, cowlike::CowLike};
use channel_id::ChannelId;
use channel_sender::ChannelSender;
use entity_access_core::models::{
    AdminParticipantRole, EntityAccessReceipt, EntityType, MemberParticipantRole,
};
use macro_user_id::user_id::MacroUserIdStr;
use pagination_types::{CreatedAt, PaginateOn, Query};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

mod access_requests;
mod import;

#[cfg(test)]
mod test;

/// Service implementation backed by a [`ChannelRepo`].
#[derive(Clone)]
pub struct ChannelServiceImpl<
    R,
    E = NoopChannelEventDispatcher,
    P = NoopChannelReferenceSharePermissions,
    F = UnavailableChannelPictureFiles,
> {
    repo: R,
    events: E,
    reference_share_permissions: P,
    picture_files: F,
    agent_direct_messages: Option<Arc<dyn super::agent_dm::AgentDirectMessages>>,
    /// Fail-closed when unset: comment references are withheld.
    comment_parent_access: Option<Arc<dyn CommentParentAccess>>,
}

/// Fail-closed picture metadata source for contexts that do not wire uploads.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnavailableChannelPictureFiles;

impl ChannelPictureFiles for UnavailableChannelPictureFiles {
    async fn get_picture_file(&self, _file_id: Uuid) -> anyhow::Result<Option<ChannelPictureFile>> {
        anyhow::bail!("channel picture uploads are not configured")
    }
}

/// No-op event dispatcher used by read-only contexts.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopChannelEventDispatcher;

impl ChannelEventDispatcher for NoopChannelEventDispatcher {
    fn dispatch(&self, _event: ChannelEvent) {}
}

/// No-op reference-sharing service used by read-only contexts.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopChannelReferenceSharePermissions;

impl ChannelReferenceSharePermissions for NoopChannelReferenceSharePermissions {
    type Err = anyhow::Error;

    async fn update_channel_share_permissions_for_referenced_items(
        &self,
        _actor: MacroUserIdStr<'static>,
        _channel_id: Uuid,
        items: Vec<ReferencedShareItem>,
    ) -> Result<Vec<ReferenceShareResult>, Self::Err> {
        Ok(items
            .into_iter()
            .map(|item| ReferenceShareResult {
                entity_id: item.entity_id().to_string(),
                entity_type: item.entity_type(),
                outcome: crate::models::ReferenceShareOutcome::NotPermitted,
            })
            .collect())
    }
}

impl<R> ChannelServiceImpl<R, NoopChannelEventDispatcher, NoopChannelReferenceSharePermissions>
where
    R: ChannelRepo,
{
    /// Create a new read-only service with no-op side-effect dependencies.
    pub fn new(repo: R) -> Self {
        Self {
            repo,
            events: NoopChannelEventDispatcher,
            reference_share_permissions: NoopChannelReferenceSharePermissions,
            picture_files: UnavailableChannelPictureFiles,
            agent_direct_messages: None,
            comment_parent_access: None,
        }
    }
}

impl<R, E, P> ChannelServiceImpl<R, E, P> {
    /// Create a new service with outbound dependencies wired.
    pub fn with_dependencies(repo: R, events: E, reference_share_permissions: P) -> Self {
        Self {
            repo,
            events,
            reference_share_permissions,
            picture_files: UnavailableChannelPictureFiles,
            agent_direct_messages: None,
            comment_parent_access: None,
        }
    }
}

impl<R, E, P, F> ChannelServiceImpl<R, E, P, F> {
    /// Enable private conversations with authorized agent personas.
    pub fn with_agent_direct_messages(
        mut self,
        service: Arc<dyn super::agent_dm::AgentDirectMessages>,
    ) -> Self {
        self.agent_direct_messages = Some(service);
        self
    }

    /// Authorize comment references through the commented entity's permissions.
    pub fn with_comment_parent_access(mut self, access: Arc<dyn CommentParentAccess>) -> Self {
        self.comment_parent_access = Some(access);
        self
    }

    /// Wire the static-file metadata source used to authorize channel pictures.
    pub fn with_picture_files<F2: ChannelPictureFiles>(
        self,
        picture_files: F2,
    ) -> ChannelServiceImpl<R, E, P, F2> {
        ChannelServiceImpl {
            repo: self.repo,
            events: self.events,
            reference_share_permissions: self.reference_share_permissions,
            picture_files,
            agent_direct_messages: self.agent_direct_messages,
            comment_parent_access: self.comment_parent_access,
        }
    }
}

/// Whether a stored mention is the one `options` asks to record.
fn mention_matches(mention: &EntityMention, options: &CreateEntityMentionOptions) -> bool {
    mention.source_entity_type == options.source_entity_type
        && mention.source_entity_id == options.source_entity_id
        && mention.entity_type == options.entity_type
        && mention.entity_id == options.entity_id
        && mention.user_id == options.user_id
}

fn require_user_actor(actor: &Sender) -> Result<MacroUserIdStr<'static>, ChannelMutationErr> {
    actor
        .as_user()
        .cloned()
        .ok_or_else(|| ChannelMutationErr::BadRequest("authenticated user required".to_string()))
}

fn participant_ids(participants: &[ChannelParticipant]) -> Vec<MacroUserIdStr<'static>> {
    participants
        .iter()
        .filter_map(|p| MacroUserIdStr::try_from(p.user_id.clone()).ok())
        .collect()
}

impl<R, E, P, F> ChannelServiceImpl<R, E, P, F>
where
    R: ChannelRepo,
    E: ChannelEventDispatcher,
    P: ChannelReferenceSharePermissions,
    F: ChannelPictureFiles,
{
    #[tracing::instrument(err, skip(self, req))]
    async fn create_channel(
        &self,
        actor: Sender,
        _actor_org_id: Option<i64>,
        req: crate::models::CreateChannelRequest,
    ) -> Result<crate::models::CreateChannelResponse, ChannelMutationErr> {
        let owner = require_user_actor(&actor)?;
        self.create_owned_channel(owner.clone(), Sender::new_from_user(owner), None, req)
            .await
    }

    #[tracing::instrument(err, skip(self, req))]
    async fn create_system_channel(
        &self,
        owner: MacroUserIdStr<'static>,
        req: crate::models::CreateChannelRequest,
    ) -> Result<crate::models::CreateChannelResponse, ChannelMutationErr> {
        self.create_channel_on_behalf(owner, bot_id::MACRO_SYSTEM_BOT_ID, req)
            .await
    }

    #[tracing::instrument(err, skip(self, req))]
    async fn create_channel_on_behalf(
        &self,
        owner: MacroUserIdStr<'static>,
        actor: BotId,
        req: crate::models::CreateChannelRequest,
    ) -> Result<crate::models::CreateChannelResponse, ChannelMutationErr> {
        self.create_owned_channel(owner.clone(), Sender::new_from_bot(actor), Some(owner), req)
            .await
    }

    async fn create_owned_channel(
        &self,
        owner: MacroUserIdStr<'static>,
        activity_actor: Sender,
        on_behalf_of: Option<MacroUserIdStr<'static>>,
        req: crate::models::CreateChannelRequest,
    ) -> Result<crate::models::CreateChannelResponse, ChannelMutationErr> {
        if req.auto_join_team && req.channel_type != CreateChannelType::Team {
            return Err(ChannelMutationErr::BadRequest(
                "auto-join is only available for team channels".to_string(),
            ));
        }
        if req.channel_type == CreateChannelType::Team {
            let team_id = req.team_id.ok_or_else(|| {
                ChannelMutationErr::BadRequest("team id missing for team channel type".to_string())
            })?;
            let has_team = self
                .repo
                .user_has_team(owner.as_ref().to_string(), team_id)
                .await
                .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
            if !has_team {
                return Err(ChannelMutationErr::Unauthorized(
                    "you do not have access to that team".to_string(),
                ));
            }
        }

        if req.team_id.is_some() && req.channel_type != CreateChannelType::Team {
            return Err(ChannelMutationErr::BadRequest(
                "team channels need team channel type".to_string(),
            ));
        }

        let org_id = None;
        if req.participants.is_empty() && req.channel_type != CreateChannelType::Private {
            return Err(ChannelMutationErr::BadRequest(
                "participants must be a non-empty list of 'macro|<email>'".to_string(),
            ));
        }

        let channel_type = ChannelType::from(req.channel_type);
        let channel_name = req.name.clone();

        let created_channel = self
            .create_channel_record(owner.copied(), org_id, req)
            .await?;

        self.events.dispatch(ChannelEvent::ChannelCreated {
            channel_id: created_channel.id,
            actor: activity_actor,
            on_behalf_of,
            channel_type,
            channel_name,
            participant_user_ids: created_channel.participant_user_ids,
        });

        Ok(crate::models::CreateChannelResponse {
            id: created_channel.id.to_string(),
        })
    }

    #[tracing::instrument(err, skip(self, command))]
    async fn ensure_dms(&self, command: EnsureDms) -> Result<EnsureDmsSummary, ChannelMutationErr> {
        let mut summary = EnsureDmsSummary::default();
        for request in command.into_requests() {
            let user_lo = request.pair.lo().as_ref().to_string();
            let user_hi = request.pair.hi().as_ref().to_string();
            match self.ensure_one_dm(request.pair, request.owner).await {
                Ok(GetOrCreateChannelResponse {
                    action: GetOrCreateAction::Create,
                    ..
                }) => summary.created += 1,
                Ok(GetOrCreateChannelResponse {
                    action: GetOrCreateAction::Get,
                    ..
                }) => summary.existing += 1,
                Err(error) => {
                    summary.failed += 1;
                    tracing::error!(
                        error=?error,
                        user_lo,
                        user_hi,
                        "unable to ensure teammate direct message"
                    );
                }
            }
        }
        Ok(summary)
    }

    #[tracing::instrument(err, skip(self, recipient_id))]
    async fn get_or_create_dm(
        &self,
        actor: Sender,
        GetOrCreateDmRequest { recipient_id }: GetOrCreateDmRequest,
    ) -> Result<GetOrCreateChannelResponse, ChannelMutationErr> {
        let actor = require_user_actor(&actor)?;
        if let Some(bot) = recipient_id.as_bot() {
            let service = self.agent_direct_messages.as_ref().ok_or_else(|| {
                ChannelMutationErr::BadRequest("Agent direct messages are unavailable".to_owned())
            })?;
            return service.get_or_create(actor, bot.bot_id()).await;
        }
        let recipient_id = recipient_id.into_user().ok_or_else(|| {
            ChannelMutationErr::BadRequest("Invalid direct message recipient".to_owned())
        })?;
        let pair = DmPair::new(actor.clone(), recipient_id).map_err(|_| {
            ChannelMutationErr::BadRequest(
                "recipient_id cannot be the same as the user_id".to_string(),
            )
        })?;
        self.ensure_one_dm(pair, actor).await
    }

    #[tracing::instrument(err, skip(self, req))]
    async fn get_or_create_private(
        &self,
        actor: Sender,
        req: GetOrCreatePrivateRequest,
    ) -> Result<GetOrCreateChannelResponse, ChannelMutationErr> {
        let actor = require_user_actor(&actor)?;
        if req.recipients.is_empty() {
            return Err(ChannelMutationErr::BadRequest(
                "recipients must be a non-empty list of 'macro|<email>'".to_string(),
            ));
        }

        let mut lookup = req.recipients.clone();
        lookup.insert(actor.clone());
        let existing_channel_id = self
            .repo
            .maybe_get_private_channel(lookup)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;

        self.get_or_create_channel(
            existing_channel_id,
            actor,
            None,
            crate::models::CreateChannelRequest {
                name: None,
                channel_type: CreateChannelType::Private,
                team_id: None,
                auto_join_team: false,
                participants: req.recipients,
            },
        )
        .await
    }

    #[tracing::instrument(err, skip(self, access, req))]
    async fn patch_channel(
        &self,
        access: EntityAccessReceipt<MemberParticipantRole>,
        mut req: PatchChannelRequest,
    ) -> Result<(), ChannelMutationErr> {
        if req.channel_name.is_none()
            && req.convert_to_team_channel.is_none()
            && req.auto_join_team.is_none()
        {
            return Ok(());
        }

        if (req.convert_to_team_channel.is_some() || req.auto_join_team.is_some())
            && !access
                .entity_permission()
                .satisfies::<AdminParticipantRole>()
        {
            return Err(ChannelMutationErr::Forbidden(
                "converting a channel or changing auto-join requires channel admin access"
                    .to_string(),
            ));
        }

        if access.entity().entity_type != EntityType::Channel {
            return Err(ChannelMutationErr::BadRequest(
                "channel access receipt required".into(),
            ));
        }
        let actor = access
            .get_authenticated_user()
            .cloned()
            .map_err(|_| ChannelMutationErr::Unauthorized("authenticated user required".into()))?;
        let channel_id = Uuid::parse_str(&access.entity().entity_id)
            .map_err(|error| ChannelMutationErr::BadRequest(error.to_string()))?;
        let info = self
            .repo
            .get_channel_info(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        if matches!(info.channel_type, ChannelType::DirectMessage) && req.channel_name.is_some() {
            return Err(ChannelMutationErr::BadRequest(
                "cannot change channel_name for direct message channels".to_string(),
            ));
        }

        let converting_to_team =
            req.convert_to_team_channel == Some(true) && info.channel_type != ChannelType::Team;
        // An agent DM is its owner's alone. A team channel is open to their
        // team, and to the team scope of the personas their team owns.
        if converting_to_team
            && self
                .repo
                .is_direct_agent_conversation(channel_id)
                .await
                .map_err(|e| ChannelMutationErr::Repo(e.into()))?
        {
            return Err(ChannelMutationErr::BadRequest(
                "an agent DM cannot become a team channel".to_string(),
            ));
        }
        let converting_to_private =
            req.convert_to_team_channel == Some(false) && info.channel_type == ChannelType::Team;
        let team_id = if converting_to_team {
            Some(
                self.repo
                    .get_user_team_id(&actor)
                    .await
                    .map_err(|e| ChannelMutationErr::Repo(e.into()))?
                    .ok_or_else(|| {
                        ChannelMutationErr::BadRequest(
                            "cannot convert channel because the user does not belong to a team"
                                .to_string(),
                        )
                    })?,
            )
        } else if converting_to_private {
            req.auto_join_team = Some(false);
            None
        } else {
            info.team_id
        };

        let is_team_channel =
            info.channel_type == ChannelType::Team && !converting_to_private || converting_to_team;
        if req.auto_join_team == Some(true) && (!is_team_channel || team_id.is_none()) {
            return Err(ChannelMutationErr::BadRequest(
                "auto-join is only available for team channels".to_string(),
            ));
        }

        if converting_to_team {
            let requested_name = req
                .channel_name
                .as_deref()
                .filter(|name| !name.trim().is_empty());
            let stored_name = info.name.as_deref().filter(|name| !name.trim().is_empty());
            if requested_name.is_none() {
                req.channel_name = if stored_name.is_some() {
                    None
                } else {
                    Some(
                        self.repo
                            .resolve_channel_name(&info, actor.clone())
                            .await
                            .map_err(|e| ChannelMutationErr::Repo(e.into()))?,
                    )
                };
            }
        }

        // The stored name after the patch: it keeps the old one unless renamed.
        let channel_name = req.channel_name.clone().or_else(|| info.name.clone());
        let auto_joined = self
            .repo
            .patch_channel(channel_id, actor.as_ref().to_string(), team_id, req)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        self.dispatch_members_auto_joined(
            channel_id,
            auto_joined
                .into_iter()
                .filter_map(|id| MacroUserIdStr::try_from(id).ok())
                .collect(),
        )
        .await;
        // Every patch is announced, not only renames, so members' cached copies
        // follow a conversion or an auto-join change. An unchanged name tells
        // consumers it was not a rename.
        self.events.dispatch(ChannelEvent::ChannelUpdated {
            channel_id,
            actor,
            previous_name: info.name,
            channel_name,
        });
        Ok(())
    }

    async fn can_admin_delete_channel(
        &self,
        actor: &MacroUserIdStr<'_>,
        channel_id: Uuid,
        participants: &[ChannelParticipant],
    ) -> Result<bool, ChannelMutationErr> {
        let info = self
            .repo
            .get_channel_info(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;

        match info.channel_type {
            ChannelType::DirectMessage => Ok(false),
            ChannelType::Team => {
                let Some(team_id) = info.team_id else {
                    return Ok(false);
                };
                self.repo
                    .user_is_team_admin(actor, team_id)
                    .await
                    .map_err(|e| ChannelMutationErr::Repo(e.into()))
            }
            ChannelType::Private | ChannelType::Public => {
                let is_participant = participants
                    .iter()
                    .any(|participant| participant.user_id == actor.as_ref());
                if !is_participant {
                    return Ok(false);
                }

                let direct_agent = self
                    .repo
                    .is_direct_agent_conversation(channel_id)
                    .await
                    .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
                if direct_agent {
                    return Ok(false);
                }

                let Some(owner_id) = participants
                    .iter()
                    .find(|participant| participant.role == ParticipantRole::Owner)
                    .and_then(|participant| {
                        MacroUserIdStr::try_from(participant.user_id.as_str()).ok()
                    })
                else {
                    return Ok(false);
                };

                let Some(owner_team_id) = self
                    .repo
                    .get_user_team_id(&owner_id)
                    .await
                    .map_err(|e| ChannelMutationErr::Repo(e.into()))?
                else {
                    return Ok(false);
                };

                self.repo
                    .user_is_team_admin(actor, owner_team_id)
                    .await
                    .map_err(|e| ChannelMutationErr::Repo(e.into()))
            }
        }
    }

    #[tracing::instrument(err, skip(self, actor))]
    async fn delete_channel(
        &self,
        actor: Sender,
        channel_id: Uuid,
    ) -> Result<(), ChannelMutationErr> {
        let actor = require_user_actor(&actor)?;
        let participants = self
            .repo
            .get_participants(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        let is_owner = participants.iter().any(|participant| {
            participant.user_id == actor.as_ref() && participant.role == ParticipantRole::Owner
        });
        if !is_owner
            && !self
                .can_admin_delete_channel(&actor, channel_id, &participants)
                .await?
        {
            return Err(ChannelMutationErr::Forbidden(
                "only the channel owner, an admin of its team, or a participating workspace admin of its owner's team can delete this channel"
                    .to_string(),
            ));
        }
        // Read before the delete: the memberships go with the channel.
        let participant_user_ids = participant_ids(&participants);
        self.repo
            .delete_channel(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        self.events.dispatch(ChannelEvent::ChannelDeleted {
            channel_id,
            actor: Sender::new_from_user(actor),
            participant_user_ids,
        });
        Ok(())
    }

    #[tracing::instrument(err, skip(self, req))]
    async fn add_participants(
        &self,
        actor: Sender,
        channel_id: Uuid,
        req: AddParticipantsRequest,
    ) -> Result<(), ChannelMutationErr> {
        let actor_user = require_user_actor(&actor)?;
        let info = self
            .repo
            .get_channel_info(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        if info.channel_type == ChannelType::DirectMessage {
            return Err(ChannelMutationErr::BadRequest(
                "cannot add/remove participants from direct message channels".to_string(),
            ));
        }

        let mut membership_changed = false;
        for participant in &req.participants {
            let participant_changed = self
                .repo
                .add_participant(channel_id, participant.copied(), ParticipantRole::Member)
                .await
                .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
            membership_changed |= participant_changed;
        }
        if membership_changed {
            self.repo
                .touch_channel_updated_at(channel_id)
                .await
                .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        }

        let active_participants = self
            .repo
            .get_participants(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;

        let channel_metadata = self
            .repo
            .get_channel_metadata(channel_id, actor_user.clone())
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        let active_participant_user_ids = participant_ids(&active_participants);
        self.events.dispatch(ChannelEvent::ParticipantsAdded {
            channel_id,
            channel_type: info.channel_type,
            active_participant_user_ids,
            invited_by: Sender::new_from_user(actor_user),
            recipient_user_ids: req.participants.into_iter().collect(),
            metadata: channel_metadata,
            message_content: None,
        });

        Ok(())
    }

    #[tracing::instrument(err, skip(self, req))]
    async fn remove_participants(
        &self,
        actor: Sender,
        channel_id: Uuid,
        req: RemoveParticipantsRequest,
    ) -> Result<(), ChannelMutationErr> {
        let actor_user = require_user_actor(&actor)?;
        let info = self
            .repo
            .get_channel_info(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        if info.channel_type == ChannelType::DirectMessage {
            return Err(ChannelMutationErr::BadRequest(
                "cannot add or remove participants from direct message channel".to_string(),
            ));
        }
        let active_participants = self
            .repo
            .get_participants(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        let targets_owner = active_participants
            .iter()
            .any(|p| p.role == ParticipantRole::Owner && req.participants.contains(&p.user_id));
        if targets_owner {
            return Err(ChannelMutationErr::Unauthorized(
                "cannot remove the channel owner".to_string(),
            ));
        }
        for participant in &req.participants {
            self.repo
                .remove_participant(channel_id, participant.clone())
                .await
                .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        }
        self.events.dispatch(ChannelEvent::ParticipantsRemoved {
            channel_id,
            channel_type: info.channel_type,
            actor: actor_user,
            removed_user_ids: req
                .participants
                .into_iter()
                .filter_map(|id| MacroUserIdStr::try_from(id).ok())
                .collect(),
        });
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_channel_join_code(
        &self,
        channel_id: Uuid,
    ) -> Result<ChannelJoinCodeResponse, ChannelMutationErr> {
        let info = self
            .repo
            .get_channel_info(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        if info.channel_type != ChannelType::Private {
            return Err(ChannelMutationErr::Forbidden(
                "join links are only available for private channels".to_string(),
            ));
        }

        let join_code = self
            .repo
            .get_or_create_channel_join_code(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        Ok(ChannelJoinCodeResponse { join_code })
    }

    #[tracing::instrument(err, skip(self))]
    async fn join_channel(
        &self,
        actor: Sender,
        channel_id: Uuid,
    ) -> Result<(), ChannelMutationErr> {
        let info = self
            .repo
            .get_channel_info(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        if info.channel_type == ChannelType::DirectMessage {
            return Err(ChannelMutationErr::BadRequest(
                "cannot join direct message channel".to_string(),
            ));
        }
        self.join_channel_with_info(actor, info).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn join_channel_by_code(
        &self,
        actor: Sender,
        join_code: Uuid,
    ) -> Result<(), ChannelMutationErr> {
        let info = self
            .repo
            .get_channel_info_by_join_code(join_code)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?
            .ok_or_else(|| {
                ChannelMutationErr::NotFound("channel join code not found".to_string())
            })?;
        if info.channel_type != ChannelType::Private {
            return Err(ChannelMutationErr::Forbidden(
                "join links are only valid for private channels".to_string(),
            ));
        }
        self.join_channel_with_info(actor, info).await
    }

    async fn join_channel_with_info(
        &self,
        actor: Sender,
        info: crate::models::ChannelInfo,
    ) -> Result<(), ChannelMutationErr> {
        let actor_user = require_user_actor(&actor)?;
        let before = self
            .repo
            .get_participants(info.id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        let mut active_participant_user_ids = participant_ids(&before);
        let changed = self
            .repo
            .add_participant(info.id, actor_user.copied(), ParticipantRole::Member)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        if !changed {
            return Ok(());
        }

        self.repo
            .touch_channel_updated_at(info.id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;

        active_participant_user_ids.push(actor_user.clone());
        self.events.dispatch(ChannelEvent::ParticipantJoined {
            channel_id: info.id,
            channel_type: info.channel_type,
            user_id: Sender::new_from_user(actor_user),
            active_participant_user_ids,
        });
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn leave_channel(
        &self,
        actor: Sender,
        channel_id: Uuid,
    ) -> Result<(), ChannelMutationErr> {
        let actor_user = require_user_actor(&actor)?;
        let info = self
            .repo
            .get_channel_info(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        let participants = self
            .repo
            .get_participants(channel_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        // Bots can be channel participants; only user participants count
        // toward the minimum-membership guard.
        let user_participant_count = participants
            .iter()
            .filter(|participant| MacroUserIdStr::try_from(participant.user_id.as_str()).is_ok())
            .count();
        match (info.channel_type, user_participant_count) {
            (ChannelType::Private, 2) | (ChannelType::DirectMessage, _) => {
                return Err(ChannelMutationErr::BadRequest(
                    "cannot leave channel with only 2 participants".to_string(),
                ));
            }
            _ => {}
        }
        self.repo
            .remove_participant(channel_id, actor_user.as_ref().to_string())
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        self.events.dispatch(ChannelEvent::ParticipantsRemoved {
            channel_id,
            channel_type: info.channel_type,
            actor: actor_user.clone(),
            removed_user_ids: vec![actor_user],
        });
        Ok(())
    }
}

impl<R, E, P, F> ChannelServiceImpl<R, E, P, F>
where
    R: ChannelRepo,
    E: ChannelEventDispatcher,
    P: ChannelReferenceSharePermissions,
    F: ChannelPictureFiles,
{
    async fn ensure_one_dm(
        &self,
        pair: DmPair,
        owner: MacroUserIdStr<'static>,
    ) -> Result<GetOrCreateChannelResponse, ChannelMutationErr> {
        let participant_user_ids = vec![pair.lo().clone(), pair.hi().clone()];
        let ensured = self
            .repo
            .ensure_dm(pair, super::historical::DmCreation::Live(owner.clone()))
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;

        let action = if ensured.created {
            self.events.dispatch(ChannelEvent::ChannelCreated {
                channel_id: ensured.id,
                actor: ChannelSender::new_from_user(owner),
                on_behalf_of: None,
                channel_type: ChannelType::DirectMessage,
                channel_name: None,
                participant_user_ids,
            });
            GetOrCreateAction::Create
        } else {
            GetOrCreateAction::Get
        };
        Ok(GetOrCreateChannelResponse {
            channel_id: ensured.id.to_string(),
            action,
        })
    }

    /// Tell contacts that team auto-join added these members to a channel.
    /// The memberships are already stored, so a failed participant read is
    /// logged rather than failing the mutation; the contacts backfill repairs
    /// the missed pairs.
    async fn dispatch_members_auto_joined(
        &self,
        channel_id: Uuid,
        added_user_ids: Vec<MacroUserIdStr<'static>>,
    ) {
        if added_user_ids.is_empty() {
            return;
        }
        let participants = match self.repo.get_participants(channel_id).await {
            Ok(participants) => participants,
            Err(error) => {
                let error: anyhow::Error = error.into();
                tracing::error!(
                    error=?error,
                    %channel_id,
                    "unable to read participants after team auto-join"
                );
                return;
            }
        };
        self.events.dispatch(ChannelEvent::MembersAutoJoined {
            channel_id,
            added_user_ids,
            active_participant_user_ids: participant_ids(&participants),
        });
    }

    async fn create_channel_record<'a>(
        &self,
        owner_id: MacroUserIdStr<'a>,
        org_id: Option<i64>,
        req: crate::models::CreateChannelRequest,
    ) -> Result<crate::models::CreatedChannel, ChannelMutationErr> {
        self.repo
            .create_channel(owner_id, org_id, req)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))
    }

    async fn get_or_create_channel(
        &self,
        existing_channel_id: Option<Uuid>,
        owner_id: MacroUserIdStr<'static>,
        org_id: Option<i64>,
        create_req: crate::models::CreateChannelRequest,
    ) -> Result<GetOrCreateChannelResponse, ChannelMutationErr> {
        if let Some(channel_id) = existing_channel_id {
            return Ok(GetOrCreateChannelResponse {
                channel_id: channel_id.to_string(),
                action: GetOrCreateAction::Get,
            });
        }

        let channel_type = ChannelType::from(create_req.channel_type);
        let channel_name = create_req.name.clone();
        let owner_sender = ChannelSender::new_from_user(owner_id.clone());
        let created_channel = self
            .create_channel_record(owner_id, org_id, create_req)
            .await?;
        self.events.dispatch(ChannelEvent::ChannelCreated {
            channel_id: created_channel.id,
            actor: owner_sender,
            on_behalf_of: None,
            channel_type,
            channel_name,
            participant_user_ids: created_channel.participant_user_ids,
        });
        Ok(GetOrCreateChannelResponse {
            channel_id: created_channel.id.to_string(),
            action: GetOrCreateAction::Create,
        })
    }
}

impl<R, E, P, F> ChannelService for ChannelServiceImpl<R, E, P, F>
where
    R: ChannelRepo,
    E: ChannelEventDispatcher,
    P: ChannelReferenceSharePermissions,
    F: ChannelPictureFiles,
    anyhow::Error: From<R::Err>,
{
    #[tracing::instrument(err, skip(self, access))]
    async fn set_channel_picture(
        &self,
        access: ChannelPictureAccess,
        picture_id: Option<Uuid>,
    ) -> Result<(), ChannelMutationErr> {
        if access.entity().entity_type != EntityType::Channel {
            return Err(ChannelMutationErr::BadRequest(
                "channel access receipt required".into(),
            ));
        }
        let actor = access
            .get_authenticated_user()
            .map_err(|_| ChannelMutationErr::Unauthorized("authenticated user required".into()))?;
        let channel_id = Uuid::parse_str(&access.entity().entity_id)
            .map_err(|error| ChannelMutationErr::BadRequest(error.to_string()))?;
        let info = self
            .repo
            .get_channel_info(channel_id)
            .await
            .map_err(|error| ChannelMutationErr::Repo(error.into()))?;
        if info.channel_type == ChannelType::DirectMessage {
            return Err(ChannelMutationErr::BadRequest(
                "direct messages use the participant's profile picture".into(),
            ));
        }
        if let Some(picture_id) = picture_id {
            let file = self
                .picture_files
                .get_picture_file(picture_id)
                .await
                .map_err(ChannelMutationErr::Repo)?
                .ok_or_else(|| ChannelMutationErr::BadRequest("picture is unavailable".into()))?;
            if file.owner_id != actor.as_ref() {
                return Err(ChannelMutationErr::Forbidden(
                    "picture must belong to the caller".into(),
                ));
            }
            if !file.is_uploaded {
                return Err(ChannelMutationErr::BadRequest(
                    "picture upload is not complete".into(),
                ));
            }
            if !matches!(
                file.content_type.as_str(),
                "image/jpeg" | "image/png" | "image/webp" | "image/gif"
            ) {
                return Err(ChannelMutationErr::BadRequest(
                    "unsupported picture format".into(),
                ));
            }
        }
        let participants = self
            .repo
            .get_participants(channel_id)
            .await
            .map_err(|error| ChannelMutationErr::Repo(error.into()))?;
        let changed = self
            .repo
            .set_channel_picture(channel_id, picture_id)
            .await
            .map_err(|error| ChannelMutationErr::Repo(error.into()))?;
        if changed {
            self.events.dispatch(ChannelEvent::PictureChanged {
                actor: actor.clone(),
                channel_id,
                recipients: participant_ids(&participants),
            });
        }
        Ok(())
    }

    #[tracing::instrument(err, skip(self, channel_id), fields(channel_id = %channel_id.0))]
    async fn get_channel_attachments(
        &self,
        channel_id: ChannelId,
        query: Query<Uuid, CreatedAt, ()>,
        limit: u16,
        attachment_type: Option<ChannelAttachmentType>,
    ) -> Result<ChannelAttachmentsPage, ChannelMessagesErr> {
        let channel_id = channel_id.0;
        let limit = limit.clamp(1, 500);

        let attachments = self
            .repo
            .get_channel_attachments(channel_id, &query, limit, attachment_type)
            .await
            .map_err(anyhow::Error::from)?;

        let page = attachments
            .into_iter()
            .paginate_on(limit.into(), CreatedAt)
            .filter_on(())
            .into_page();

        Ok(page)
    }

    #[tracing::instrument(err, skip(self, channel_id), fields(channel_id = %channel_id.0))]
    async fn get_channel_participants(
        &self,
        channel_id: ChannelId,
    ) -> Result<Vec<ChannelParticipant>, ChannelMessagesErr> {
        let channel_id = channel_id.0;
        let participants = self
            .repo
            .get_channel_participants(channel_id)
            .await
            .map_err(anyhow::Error::from)?;

        Ok(participants)
    }

    #[tracing::instrument(err, skip_all, fields(user_count = user_ids.len()))]
    async fn get_user_display_names(
        &self,
        user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<HashMap<MacroUserIdStr<'static>, String>, ChannelMessagesErr> {
        let names = self
            .repo
            .get_user_display_names(&user_ids)
            .await
            .map_err(anyhow::Error::from)?;

        Ok(names)
    }

    #[tracing::instrument(err, skip(self, channel_id), fields(channel_id = %channel_id.0))]
    async fn get_channel_metadata(
        &self,
        channel_id: ChannelId,
        viewer_user_id: MacroUserIdStr<'static>,
    ) -> Result<ChannelMetadata, ChannelMessagesErr> {
        let channel_id = channel_id.0;
        let metadata = self
            .repo
            .get_channel_metadata(channel_id, viewer_user_id)
            .await
            .map_err(anyhow::Error::from)?;

        Ok(metadata)
    }

    #[tracing::instrument(err, skip_all, fields(channel_id_count = channel_ids.len()))]
    async fn batch_get_channel_previews(
        &self,
        viewer_user_id: MacroUserIdStr<'static>,
        org_id: Option<i64>,
        channel_ids: Vec<String>,
    ) -> Result<Vec<ChannelPreview>, ChannelMessagesErr> {
        let rows = self
            .repo
            .batch_get_channel_previews(&channel_ids, viewer_user_id.as_ref(), org_id)
            .await
            .map_err(anyhow::Error::from)?;

        let mut previews: Vec<ChannelPreview> = Vec::with_capacity(channel_ids.len());
        let mut found: std::collections::HashSet<String> = std::collections::HashSet::new();

        for row in rows {
            let channel_id_str = row.info.id.to_string();
            found.insert(channel_id_str.clone());
            // A channel the viewer may not view keeps only its id: no name
            // (a direct message's name lists its participants), type or
            // picture.
            if !row.has_access {
                previews.push(ChannelPreview::NoAccess(WithChannelId {
                    channel_id: channel_id_str,
                }));
                continue;
            }
            let channel_type = row.info.channel_type;
            let channel_name = self
                .repo
                .resolve_channel_name(&row.info, viewer_user_id.clone())
                .await
                .map_err(anyhow::Error::from)?;
            previews.push(ChannelPreview::Access(ChannelPreviewData {
                profile_picture_id: row.profile_picture_id,
                channel_id: channel_id_str,
                channel_name,
                channel_type,
            }));
        }

        for id in channel_ids {
            if !found.contains(&id) {
                previews.push(ChannelPreview::DoesNotExist(WithChannelId {
                    channel_id: id,
                }));
            }
        }

        Ok(previews)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_activities(&self, user_id: String) -> Result<Vec<Activity>, ChannelMessagesErr> {
        let activities = self
            .repo
            .get_activities(user_id)
            .await
            .map_err(anyhow::Error::from)?;

        Ok(activities)
    }

    #[tracing::instrument(err, skip(self))]
    async fn post_activity(
        &self,
        access: EntityAccessReceipt<MemberParticipantRole>,
        activity_type: ActivityType,
    ) -> Result<Activity, ChannelMutationErr> {
        if access.entity().entity_type != EntityType::Channel {
            return Err(ChannelMutationErr::BadRequest(
                "channel access receipt required".to_string(),
            ));
        }
        let channel_id = Uuid::parse_str(&access.entity().entity_id)
            .map_err(|error| ChannelMutationErr::BadRequest(error.to_string()))?;
        let actor = access.get_authenticated_user().map_err(|_| {
            ChannelMutationErr::Unauthorized("authenticated user required".to_string())
        })?;

        let activity = self
            .repo
            .set_activity(actor.as_ref().to_string(), channel_id, activity_type)
            .await
            .map_err(anyhow::Error::from)?;

        Ok(activity)
    }

    #[tracing::instrument(
        err,
        skip(self, user_id),
        fields(comment_parents = tracing::field::Empty, references = tracing::field::Empty)
    )]
    async fn get_attachment_references(
        &self,
        entity_type: String,
        entity_id: String,
        user_id: String,
    ) -> Result<Vec<AttachmentEntityReference>, ChannelMessagesErr> {
        if matches!(
            entity_type.as_str(),
            "crm_company" | "crm_contact" | "crm_pipeline"
        ) {
            let Some(access) = &self.comment_parent_access else {
                return Ok(Vec::new());
            };
            if !access
                .can_view_parent(&user_id, &entity_type, &entity_id)
                .await
                .map_err(ChannelMessagesErr::Repo)?
            {
                return Ok(Vec::new());
            }
        }
        let mut references = self
            .repo
            .get_attachment_references(&entity_type, &entity_id, &user_id)
            .await
            .map_err(anyhow::Error::from)
            .map_err(ChannelMessagesErr::Repo)?;

        // Channel rows are scoped to the viewer's channels in the repo; comment
        // rows come back for every parent and are authorized here.
        let parents: HashSet<(String, String)> = references
            .iter()
            .filter_map(|reference| match reference {
                AttachmentEntityReference::Comment(comment) => Some((
                    comment.parent_entity_type.clone(),
                    comment.parent_entity_id.clone(),
                )),
                _ => None,
            })
            .collect();
        let span = tracing::Span::current();
        span.record("comment_parents", parents.len());

        let mut viewable_parents = HashSet::new();
        if let Some(access) = &self.comment_parent_access {
            for (parent_type, parent_id) in parents {
                if access
                    .can_view_parent(&user_id, &parent_type, &parent_id)
                    .await
                    .map_err(ChannelMessagesErr::Repo)?
                {
                    viewable_parents.insert((parent_type, parent_id));
                }
            }
        }
        references.retain(|reference| match reference {
            AttachmentEntityReference::Comment(comment) => viewable_parents.contains(&(
                comment.parent_entity_type.clone(),
                comment.parent_entity_id.clone(),
            )),
            _ => true,
        });
        span.record("references", references.len());

        Ok(references)
    }

    async fn create_channel(
        &self,
        actor: Sender,
        _actor_org_id: Option<i64>,
        req: crate::models::CreateChannelRequest,
    ) -> Result<crate::models::CreateChannelResponse, ChannelMutationErr> {
        ChannelServiceImpl::create_channel(self, actor, None, req).await
    }

    async fn create_system_channel(
        &self,
        owner: MacroUserIdStr<'static>,
        req: crate::models::CreateChannelRequest,
    ) -> Result<crate::models::CreateChannelResponse, ChannelMutationErr> {
        ChannelServiceImpl::create_system_channel(self, owner, req).await
    }

    async fn create_channel_on_behalf(
        &self,
        owner: MacroUserIdStr<'static>,
        actor: BotId,
        req: crate::models::CreateChannelRequest,
    ) -> Result<crate::models::CreateChannelResponse, ChannelMutationErr> {
        ChannelServiceImpl::create_channel_on_behalf(self, owner, actor, req).await
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn auto_join_by_team_id(
        &self,
        team_id: &Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), ChannelMutationErr> {
        let channel_ids = self
            .repo
            .auto_join_by_team_id(team_id, user_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        for channel_id in channel_ids {
            self.dispatch_members_auto_joined(channel_id, vec![user_id.clone().into_owned()])
                .await;
        }
        Ok(())
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn leave_by_team_id(
        &self,
        team_id: &Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, ChannelMutationErr> {
        self.repo
            .leave_by_team_id(team_id, user_id)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))
    }

    #[tracing::instrument(err, skip(self, user_id, channel_ids))]
    async fn restore_by_channel_ids(
        &self,
        user_id: &MacroUserIdStr<'_>,
        channel_ids: &[Uuid],
    ) -> Result<(), ChannelMutationErr> {
        self.repo
            .restore_by_channel_ids(user_id, channel_ids)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))
    }

    async fn ensure_dms(&self, command: EnsureDms) -> Result<EnsureDmsSummary, ChannelMutationErr> {
        ChannelServiceImpl::ensure_dms(self, command).await
    }

    async fn get_or_create_dm(
        &self,
        actor: Sender,
        req: GetOrCreateDmRequest,
    ) -> Result<GetOrCreateChannelResponse, ChannelMutationErr> {
        ChannelServiceImpl::get_or_create_dm(self, actor, req).await
    }

    #[tracing::instrument(err, skip_all, fields(found = tracing::field::Empty))]
    async fn find_direct_message(
        &self,
        user_id: MacroUserIdStr<'static>,
        recipient_id: MacroUserIdStr<'static>,
    ) -> Result<Option<Uuid>, ChannelMessagesErr> {
        // There is no DM with yourself; get-or-create refuses to make one.
        if user_id == recipient_id {
            return Ok(None);
        }
        let channel_id = self
            .repo
            .maybe_get_dm(user_id, recipient_id)
            .await
            .map_err(anyhow::Error::from)?;
        tracing::Span::current().record("found", channel_id.is_some());
        Ok(channel_id)
    }

    #[tracing::instrument(err, skip_all, fields(channel_id = %channel_id, viewed = tracing::field::Empty))]
    async fn channel_viewed_at(
        &self,
        user_id: MacroUserIdStr<'static>,
        channel_id: Uuid,
    ) -> Result<Option<chrono::DateTime<chrono::Utc>>, ChannelMessagesErr> {
        let viewed_at = self
            .repo
            .get_viewed_at(user_id, channel_id)
            .await
            .map_err(anyhow::Error::from)?;
        tracing::Span::current().record("viewed", viewed_at.is_some());
        Ok(viewed_at)
    }

    async fn get_or_create_private(
        &self,
        actor: Sender,
        req: GetOrCreatePrivateRequest,
    ) -> Result<GetOrCreateChannelResponse, ChannelMutationErr> {
        ChannelServiceImpl::get_or_create_private(self, actor, req).await
    }

    async fn share_referenced_items_with_channel(
        &self,
        actor: MacroUserIdStr<'static>,
        channel_id: ChannelId,
        items: Vec<ReferencedShareItem>,
    ) -> Result<Vec<ReferenceShareResult>, ChannelMutationErr> {
        let channel_id = channel_id.0;
        self.reference_share_permissions
            .update_channel_share_permissions_for_referenced_items(actor, channel_id, items)
            .await
            .map_err(|error| ChannelMutationErr::Repo(error.into()))
    }

    async fn patch_channel(
        &self,
        access: EntityAccessReceipt<MemberParticipantRole>,
        req: PatchChannelRequest,
    ) -> Result<(), ChannelMutationErr> {
        ChannelServiceImpl::patch_channel(self, access, req).await
    }

    async fn delete_channel(
        &self,
        actor: Sender,
        channel_id: ChannelId,
    ) -> Result<(), ChannelMutationErr> {
        let channel_id = channel_id.0;
        ChannelServiceImpl::delete_channel(self, actor, channel_id).await
    }

    async fn add_participants(
        &self,
        actor: Sender,
        channel_id: ChannelId,
        req: AddParticipantsRequest,
    ) -> Result<(), ChannelMutationErr> {
        let channel_id = channel_id.0;
        ChannelServiceImpl::add_participants(self, actor, channel_id, req).await
    }

    async fn remove_participants(
        &self,
        actor: Sender,
        channel_id: ChannelId,
        req: RemoveParticipantsRequest,
    ) -> Result<(), ChannelMutationErr> {
        let channel_id = channel_id.0;
        ChannelServiceImpl::remove_participants(self, actor, channel_id, req).await
    }

    async fn get_channel_join_code(
        &self,
        channel_id: ChannelId,
    ) -> Result<ChannelJoinCodeResponse, ChannelMutationErr> {
        let channel_id = channel_id.0;
        ChannelServiceImpl::get_channel_join_code(self, channel_id).await
    }

    async fn join_channel(
        &self,
        actor: Sender,
        channel_id: ChannelId,
    ) -> Result<(), ChannelMutationErr> {
        let channel_id = channel_id.0;
        ChannelServiceImpl::join_channel(self, actor, channel_id).await
    }

    async fn join_channel_by_code(
        &self,
        actor: Sender,
        join_code: Uuid,
    ) -> Result<(), ChannelMutationErr> {
        ChannelServiceImpl::join_channel_by_code(self, actor, join_code).await
    }

    async fn leave_channel(
        &self,
        actor: Sender,
        channel_id: ChannelId,
    ) -> Result<(), ChannelMutationErr> {
        let channel_id = channel_id.0;
        ChannelServiceImpl::leave_channel(self, actor, channel_id).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn create_entity_mention(
        &self,
        options: CreateEntityMentionOptions,
    ) -> Result<EntityMention, ChannelMutationErr> {
        let requested = options.clone();
        let inserted = self
            .repo
            .create_entity_mention(options)
            .await
            .map_err(anyhow::Error::from)
            .map_err(ChannelMutationErr::Repo)?;
        match inserted {
            EntityMentionInsert::Created(mention) => {
                self.events.dispatch(ChannelEvent::EntityMentionCreated {
                    mention: mention.clone(),
                });
                Ok(mention)
            }
            // A retried write: the mention is already recorded and announced.
            EntityMentionInsert::Existing(mention) if mention_matches(&mention, &requested) => {
                Ok(mention)
            }
            EntityMentionInsert::Existing(_) => Err(ChannelMutationErr::BadRequest(
                "mention id is already used by another mention".to_string(),
            )),
        }
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_entity_mention(
        &self,
        id: Uuid,
    ) -> Result<Option<EntityMention>, ChannelMutationErr> {
        self.repo
            .get_entity_mention_by_id(id)
            .await
            .map_err(anyhow::Error::from)
            .map_err(ChannelMutationErr::Repo)
    }

    #[tracing::instrument(err, skip(self))]
    async fn delete_entity_mention(&self, id: Uuid) -> Result<bool, ChannelMutationErr> {
        let mention = self
            .repo
            .delete_entity_mention_by_id(id)
            .await
            .map_err(anyhow::Error::from)
            .map_err(ChannelMutationErr::Repo)?;
        let deleted = mention.is_some();
        if let Some(mention) = mention {
            self.events
                .dispatch(ChannelEvent::EntityMentionDeleted { mention });
        }
        Ok(deleted)
    }
}

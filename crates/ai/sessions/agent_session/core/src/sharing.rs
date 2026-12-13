//! Sharing policy for persisted agent sessions.

use bot_id::BotId;
use entity_access_core::models::{
    EntityAccessReceipt, EntityType, OwnerAccessLevel, RequiredPermission, ViewAccessLevel,
};
use harness_id::HarnessSlug;
use permissions_types::share_permission::{
    LinkShare, LinkShareState, SharePermissionV2, UpdateSharePermissionRequestV2,
    access_level::AccessLevel,
    channel_share_permission::UpdateOperation,
    team_share::{
        AuthorizedTeamShareCommand, TeamShareFacts, TeamShareLevel, TeamShareRequest,
        authorize_team_share,
    },
};

use super::{
    error::{AgentSessionError, Result},
    model::AgentSessionId,
};

#[cfg(test)]
mod test;

/// Who owns the bot a session runs as, for deciding what its originating
/// channel may do with the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionBotOwnership {
    /// A user's private agent.
    User,
    /// A team agent, or a first-party system bot that belongs to everyone.
    Shared,
}

/// The access the channel a session was invoked from gets to it.
///
/// The invocation was public there, so the channel may always watch. It may
/// also steer, unless the bot is someone's private agent: those sessions
/// only their owner drives.
pub fn originating_channel_access(bot: SessionBotOwnership) -> AccessLevel {
    match bot {
        SessionBotOwnership::User => AccessLevel::View,
        SessionBotOwnership::Shared => AccessLevel::Edit,
    }
}

/// Why a session whose agent runs on a machine refuses a public link above
/// View: on such a session, edit access steers an agent on someone's machine.
pub const MACHINE_PUBLIC_LINK_MESSAGE: &str = "sessions that run on a machine can only be shared publicly as view-only; share it with your team or a channel to let others edit";

/// Whether a session with `bot` and the stored `harness` slug runs on a
/// machine its operator hosts (a paired `macrod` machine or another runtime
/// that dials in): the sessions `agent_harness_core::model::AgentKind::for_session`
/// resolves to `External`. Fixed system bots never do, whatever their slug;
/// a slug that names no runtime counts as a machine, so the check fails closed.
pub fn runs_on_machine(bot: BotId, harness: &str) -> bool {
    const FIXED_RUNTIME_BOTS: [BotId; 4] = [
        bot_id::MACRO_CODER_BOT_ID,
        bot_id::CURSOR_BOT_ID,
        bot_id::CODEX_BOT_ID,
        bot_id::MACRO_NEW_BOT_ID,
    ];
    if FIXED_RUNTIME_BOTS.contains(&bot) {
        return false;
    }
    !matches!(
        HarnessSlug::parse(harness),
        Ok(HarnessSlug::Cursor
            | HarnessSlug::CodexCloud
            | HarnessSlug::InMemory
            | HarnessSlug::MacroInMemory)
    )
}

/// The link a session carries after `request` is applied to `current`, as
/// the repository writes it: a new scope without a level, or a level reset to
/// `null`, is View; a level change without a link leaves the link off.
pub fn link_after(
    current: LinkShareState,
    request: &UpdateSharePermissionRequestV2,
) -> LinkShareState {
    let level = || {
        request
            .link_share_access_level
            .flatten()
            .unwrap_or(AccessLevel::View)
    };
    match (request.link_share, current) {
        (Some(None), _) => LinkShareState::Off,
        (Some(Some(scope)), _) => LinkShareState::On {
            scope,
            level: level(),
        },
        (None, LinkShareState::Off) => LinkShareState::Off,
        (None, LinkShareState::On { scope, level: kept }) => LinkShareState::On {
            scope,
            level: if request.link_share_access_level.is_some() {
                level()
            } else {
                kept
            },
        },
    }
}

/// Persistence capability for session sharing, independent of transport.
pub trait SessionSharingRepo: Send + Sync + 'static {
    /// Whether the session's agent runs on a machine its operator hosts
    /// (see [`runs_on_machine`]), read from the session row.
    fn runs_on_machine(&self, id: AgentSessionId) -> impl Future<Output = Result<bool>> + Send;
    /// Whether the session belongs to a private user-persona conversation.
    fn is_private_conversation(
        &self,
        id: AgentSessionId,
    ) -> impl Future<Output = Result<bool>> + Send;
    /// Read canonical sharing settings and direct channel grants.
    fn permissions(
        &self,
        id: AgentSessionId,
    ) -> impl Future<Output = Result<SharePermissionV2>> + Send;

    /// Load actual ownership, team membership, and explicit sharing facts.
    fn team_share_facts(
        &self,
        id: AgentSessionId,
    ) -> impl Future<Output = Result<TeamShareFacts>> + Send;

    /// Atomically persist sharing settings and grants, rechecking team facts.
    fn update_permissions(
        &self,
        id: AgentSessionId,
        request: UpdateSharePermissionRequestV2,
        team_share: Option<AuthorizedTeamShareCommand>,
    ) -> impl Future<Output = Result<SharePermissionV2>> + Send;
}

/// Authorized use cases exposed to sharing adapters.
pub trait SessionSharing: Send + Sync + 'static {
    /// Read settings for a session the caller can view.
    fn permissions(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<SharePermissionV2>> + Send;

    /// Change sharing only after owner access has been established.
    fn update_permissions(
        &self,
        access: &EntityAccessReceipt<OwnerAccessLevel>,
        request: UpdateSharePermissionRequestV2,
    ) -> impl Future<Output = Result<SharePermissionV2>> + Send;
}

/// Session-sharing service; policy lives here and storage remains behind its port.
pub struct SessionSharingService<R> {
    repo: R,
}

impl<R> SessionSharingService<R> {
    /// Construct sharing use cases over a repository.
    pub fn new(repo: R) -> Self {
        Self { repo }
    }
}

fn session_id<T: RequiredPermission>(access: &EntityAccessReceipt<T>) -> Result<AgentSessionId> {
    if access.entity().entity_type != EntityType::AgentSession {
        return Err(AgentSessionError::Forbidden);
    }
    let id = macro_uuid::Uuid::parse_str(&access.entity().entity_id)
        .map_err(|_| AgentSessionError::InvalidSharing("invalid agent session id"))?;
    Ok(AgentSessionId::new_from_uuid(id))
}

fn validate(request: &UpdateSharePermissionRequestV2) -> Result<()> {
    if request.link_share_access_level.flatten() == Some(AccessLevel::Owner) {
        return Err(AgentSessionError::InvalidSharing(
            "links cannot grant owner access",
        ));
    }
    for grant in request.channel_share_permissions.iter().flatten() {
        if macro_uuid::Uuid::parse_str(&grant.channel_id).is_err() {
            return Err(AgentSessionError::InvalidSharing("invalid channel id"));
        }
        if grant.access_level == Some(AccessLevel::Owner) {
            return Err(AgentSessionError::InvalidSharing(
                "channels cannot grant owner access",
            ));
        }
        if grant.operation != UpdateOperation::Remove && grant.access_level.is_none() {
            return Err(AgentSessionError::InvalidSharing(
                "channel access level is required",
            ));
        }
    }
    Ok(())
}

impl<R: SessionSharingRepo> SessionSharing for SessionSharingService<R> {
    async fn permissions(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<SharePermissionV2> {
        self.repo.permissions(session_id(access)?).await
    }

    async fn update_permissions(
        &self,
        access: &EntityAccessReceipt<OwnerAccessLevel>,
        request: UpdateSharePermissionRequestV2,
    ) -> Result<SharePermissionV2> {
        let id = session_id(access)?;
        if self.repo.is_private_conversation(id).await? {
            return Err(AgentSessionError::InvalidSharing(
                "an agent DM is private to its owner and cannot be shared",
            ));
        }
        validate(&request)?;
        let permissions = self.repo.permissions(id).await?;
        if access.acting_user_id().map(|user| user.as_ref()) != Some(permissions.owner.as_str()) {
            return Err(AgentSessionError::Forbidden);
        }
        let current_link = permissions.link_share_state();
        let next_link = link_after(current_link, &request);
        let changes_team = request
            .team_share_access_level
            .is_some_and(|level| level != permissions.team_share_access_level);
        // Channel grants are refused in storage, grant by grant; the link
        // and team share are refused here, before anything is written.
        agent_attribution::context::refuse_sharing(next_link != current_link || changes_team)
            .map_err(|_| AgentSessionError::SharingRefused)?;
        if next_link != current_link
            && matches!(
                next_link,
                LinkShareState::On { scope: LinkShare::Public, level } if level > AccessLevel::View
            )
            && self.repo.runs_on_machine(id).await?
        {
            return Err(AgentSessionError::InvalidSharing(
                MACHINE_PUBLIC_LINK_MESSAGE,
            ));
        }
        let team_share = if request.team_share_access_level.is_some() {
            let facts = self.repo.team_share_facts(id).await?;
            authorize_team_share(
                access.acting_user_id(),
                &facts,
                TeamShareRequest {
                    access_level: request.team_share_access_level,
                    legacy_enabled: None,
                },
                TeamShareLevel::View,
            )
            .map_err(AgentSessionError::TeamSharing)?
        } else {
            None
        };
        self.repo.update_permissions(id, request, team_share).await
    }
}

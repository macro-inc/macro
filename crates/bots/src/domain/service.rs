//! Bot service implementation.

mod agent_dm;
mod harness_agents;

use super::{
    events::{BotCreatedMetadata, BotDeletedMetadata, BotMacroEvent, BotUpdatedMetadata},
    models::{
        Agent, AgentChannelScope, AgentMcpServer, AgentMcpServers, AuthenticatedBot, Bot,
        BotChannel, BotChannelListCaller, BotId, BotKind, BotOwner, BotOwnerProfile, BotToken,
        BotTokenCandidate, CreateAgentRequest, CreateBotRequest, CreateBotTokenRequest,
        CreateChannelScopedBotRequest, CreateChannelScopedBotResponse, HarnessFacts, HarnessId,
        MAX_BOT_OWNER_PROFILE_IDS, PatchAgentRequest, PatchBotRequest, ReplacedAgent,
        UpdateAgentRequest,
    },
    ports::{BotError, BotRepo, BotService, HarnessRemoved, McpAppCatalog, TeammateCoders},
    tokens,
};
use bot_token::HashedBotToken;
use channels::domain::broker_events::{ChannelMacroEvent, ChannelUpdatedMetadata};
use chrono::{DateTime, Utc};
use entity_access::domain::models::{
    BotReceiptScope, Entity, EntityAccessReceipt, EntityPermission, EntityType,
    MemberParticipantRole, ParticipantRole,
};
use harnesses::domain::ports::HarnessTeamAgents;
use macro_event_broker::MacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// Bot service implementation.
///
/// `T` answers which harnesses are agent teammates' computers, which no
/// agent may be bound to. `C` answers whether a Pipedream app slug is real.
/// [`UncheckedMcpApps`] accepts every slug; hosts that configure agents from
/// a conversation pass a directory-backed catalog instead.
#[derive(Debug, Clone)]
pub struct BotServiceImpl<R, B, T, C = UncheckedMcpApps> {
    repo: R,
    event_broker: B,
    team_agents: T,
    mcp_apps: C,
}

/// Accepts every MCP app slug without asking Pipedream.
///
/// For hosts that have no app directory. A host that applies an agent's
/// choice of apps must pass a directory-backed catalog, which refuses a slug
/// it cannot confirm.
#[derive(Debug, Clone, Copy, Default)]
pub struct UncheckedMcpApps;

impl McpAppCatalog for UncheckedMcpApps {
    async fn is_connectable_app(&self, _slug: &str) -> Result<bool, BotError> {
        Ok(true)
    }
}

impl<R, B, T, C> BotServiceImpl<R, B, T, C> {
    /// Swap the MCP app directory this service consults.
    pub fn with_mcp_apps<D>(self, mcp_apps: D) -> BotServiceImpl<R, B, T, D> {
        BotServiceImpl {
            repo: self.repo,
            event_broker: self.event_broker,
            team_agents: self.team_agents,
            mcp_apps,
        }
    }
}

impl<R, B, T> BotServiceImpl<R, B, T, UncheckedMcpApps> {
    /// Create a bot service that does not check MCP app slugs against
    /// Pipedream, reading agent teammates' computers from `team_agents`.
    pub fn new(repo: R, event_broker: B, team_agents: T) -> Self {
        Self {
            repo,
            event_broker,
            team_agents,
            mcp_apps: UncheckedMcpApps,
        }
    }
}

/// The charset a Pipedream app slug may use. Mirrors the egress proxy's
/// `McpServerSlug::parse` (restated here because bots must not depend on
/// agent_egress): a slug that fails this could never be dialed, so it is
/// refused where it is written rather than dropped where it is advertised.
fn is_app_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
}

fn validate_mcp_servers(mcp: &AgentMcpServers) -> Result<(), BotError> {
    let mut seen = std::collections::HashSet::new();
    for server in mcp.servers() {
        if !is_app_slug(&server.app_slug) {
            return Err(BotError::BadRequest(format!(
                "MCP server slug {:?} must be lowercase ascii, digits, '-' or '_'",
                server.app_slug
            )));
        }
        if server.server_name.trim().is_empty() {
            return Err(BotError::BadRequest(format!(
                "MCP server {} must have a name",
                server.app_slug
            )));
        }
        if !seen.insert(server.app_slug.as_str()) {
            return Err(BotError::BadRequest(format!(
                "MCP server {} is listed more than once",
                server.app_slug
            )));
        }
    }
    Ok(())
}

fn validate_handle(handle: &str) -> Result<(), BotError> {
    if handle.is_empty()
        || handle.len() > 64
        || !handle
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
    {
        return Err(BotError::BadRequest(
            "handle must be lowercase ascii, digits, '-' or '_'".to_string(),
        ));
    }
    Ok(())
}

/// The fields create and update requests share, borrowed for validation so
/// both paths run the exact same checks without repeating the field list.
struct AgentFields<'a> {
    name: &'a str,
    handle: &'a str,
    default_model: &'a str,
    channel_scope: AgentChannelScope,
    channel_ids: &'a [Uuid],
    mcp: &'a AgentMcpServers,
}

impl<'a> From<&'a CreateAgentRequest> for AgentFields<'a> {
    fn from(req: &'a CreateAgentRequest) -> Self {
        Self {
            name: &req.name,
            handle: &req.handle,
            default_model: &req.default_model,
            channel_scope: req.channel_scope,
            channel_ids: &req.channel_ids,
            mcp: &req.mcp,
        }
    }
}

impl<'a> From<&'a UpdateAgentRequest> for AgentFields<'a> {
    fn from(req: &'a UpdateAgentRequest) -> Self {
        Self {
            name: &req.name,
            handle: &req.handle,
            default_model: &req.default_model,
            channel_scope: req.channel_scope,
            channel_ids: &req.channel_ids,
            mcp: &req.mcp,
        }
    }
}

fn validate_agent_fields(
    AgentFields {
        name,
        handle,
        default_model,
        channel_scope,
        channel_ids,
        mcp,
    }: AgentFields<'_>,
) -> Result<(), BotError> {
    validate_mcp_servers(mcp)?;
    validate_handle(handle)?;
    if name.trim().is_empty() {
        return Err(BotError::BadRequest(
            "agent name must not be empty".to_string(),
        ));
    }
    if default_model.trim().is_empty() {
        return Err(BotError::BadRequest(
            "agent default model must not be empty".to_string(),
        ));
    }

    match channel_scope {
        AgentChannelScope::All if !channel_ids.is_empty() => Err(BotError::BadRequest(
            "global agents must not include channel ids".to_string(),
        )),
        AgentChannelScope::Selected if channel_ids.is_empty() => Err(BotError::BadRequest(
            "channel-specific agents require at least one channel".to_string(),
        )),
        AgentChannelScope::Selected
            if channel_ids
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != channel_ids.len() =>
        {
            Err(BotError::BadRequest(
                "agent channel ids must be unique".to_string(),
            ))
        }
        _ => Ok(()),
    }
}

/// Check a runtime someone chose. The `macrod` slug and a registered harness
/// travel together: the slug selects the external runtime path, the id says
/// whose daemon serves it. A binding a patch leaves alone is not re-checked,
/// so an agent whose harness was deleted stays editable until it is rebound.
fn validate_runtime(harness: &str, harness_id: Option<HarnessId>) -> Result<(), BotError> {
    if harness.trim().is_empty() {
        return Err(BotError::BadRequest(
            "agent harness must not be empty".to_string(),
        ));
    }
    match (harness == harness_id::MACROD_HARNESS_SLUG, harness_id) {
        (true, None) => Err(BotError::BadRequest(
            "agents on the macrod harness must reference a registered harness".to_string(),
        )),
        (false, Some(_)) => Err(BotError::BadRequest(
            "harness_id applies only to the macrod harness".to_string(),
        )),
        _ => Ok(()),
    }
}

fn validate_agent_request(req: &CreateAgentRequest) -> Result<(), BotError> {
    validate_runtime(&req.harness, req.harness_id)?;
    validate_agent_fields(req.into())
}

fn validate_update_agent_request(req: &UpdateAgentRequest) -> Result<(), BotError> {
    validate_agent_fields(req.into())
}

fn token_candidate_is_valid(candidate: &BotTokenCandidate, now: &DateTime<Utc>) -> bool {
    candidate.token.revoked_at.is_none()
        && candidate
            .token
            .expires_at
            .as_ref()
            .is_none_or(|expires_at| expires_at > now)
}

struct ValidatedBotToken {
    bot: AuthenticatedBot,
    token_id: Uuid,
}

impl<R, B, T, C> BotServiceImpl<R, B, T, C>
where
    R: BotRepo,
    B: MacroEventBroker,
    T: HarnessTeamAgents,
{
    fn publish_bot_event(&self, event: &BotMacroEvent) {
        drop(self.event_broker.send_event(event).inspect_err(|error| {
            tracing::error!(error=?error, "failed to schedule bot lifecycle event");
        }));
    }

    /// Tell the members of these channels that the bots in them changed: each
    /// member's copy of a channel lists its bots. The stored name goes out as
    /// both the old and the new name, which tells consumers it was not a
    /// rename. The change is already stored, so a failure is logged; the
    /// members' next full read of their channels picks it up.
    async fn announce_bot_membership(
        &self,
        actor: &MacroUserIdStr<'static>,
        mut channel_ids: Vec<Uuid>,
    ) {
        channel_ids.sort_unstable();
        channel_ids.dedup();
        if channel_ids.is_empty() {
            return;
        }
        let names = match self.repo.channel_names(&channel_ids).await {
            Ok(names) => names,
            Err(error) => {
                let error: anyhow::Error = error.into();
                tracing::error!(
                    error = ?error,
                    channels = channel_ids.len(),
                    "failed to read the channels whose bots changed"
                );
                return;
            }
        };
        for (channel_id, name) in names {
            let event = ChannelMacroEvent::updated(ChannelUpdatedMetadata {
                channel_id,
                actor: actor.clone(),
                previous_name: name.clone(),
                channel_name: name,
            });
            drop(self.event_broker.send_event(&event).inspect_err(|error| {
                tracing::error!(
                    error = ?error,
                    %channel_id,
                    "failed to schedule the update of a channel whose bots changed"
                );
            }));
        }
    }

    async fn owner_for_request(
        &self,
        caller: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
    ) -> Result<BotOwner, BotError> {
        if let Some(team_id) = team_id {
            if !self
                .repo
                .user_can_administer_team(caller.clone(), team_id)
                .await
                .map_err(|err| BotError::Repo(err.into()))?
            {
                return Err(BotError::Unauthorized);
            }
            return Ok(BotOwner::Team { team_id });
        }

        Ok(BotOwner::User {
            user_id: caller.as_ref().to_string(),
        })
    }

    async fn agent_owner_for_request(
        &self,
        caller: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
    ) -> Result<BotOwner, BotError> {
        if let Some(team_id) = team_id {
            if !self
                .repo
                .user_has_team(caller.clone(), team_id)
                .await
                .map_err(|err| BotError::Repo(err.into()))?
            {
                return Err(BotError::Unauthorized);
            }
            return Ok(BotOwner::Team { team_id });
        }

        Ok(BotOwner::User {
            user_id: caller.as_ref().to_string(),
        })
    }

    /// Ensure the resolved agent owner may run agents on a registered harness,
    /// returning the harness's facts when one is chosen.
    ///
    /// A team agent must run on a harness open to its whole team, so a
    /// teammate's mention can never execute on a machine shared only with some
    /// of them. A private agent may run on any harness its owner may use.
    async fn ensure_harness_usable(
        &self,
        owner: &BotOwner,
        harness_id: Option<HarnessId>,
        auto_accept_permissions: Option<bool>,
        binding: Binding,
    ) -> Result<Option<HarnessFacts>, BotError> {
        let Some(harness_id) = harness_id else {
            return Ok(None);
        };
        let harness_owner = self
            .repo
            .get_harness_facts(harness_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
            .ok_or_else(|| BotError::BadRequest("unknown harness".to_string()))?;
        // An agent teammate is reached by message, like any member; nothing
        // else runs on its computer but the teammate's own coding agent, and
        // only the control plane binds that, once macrod runs sessions apart
        // from the teammate (`TeammateCoders`). No API caller binds there, the
        // teammate included.
        if let Some(agent) = self
            .team_agents
            .harness_team_agent(harness_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
            && !(binding == Binding::TeammateCoder
                && matches!(owner, BotOwner::User { user_id } if user_id.as_str() == agent.as_ref()))
        {
            return Err(BotError::AgentTeammateComputer);
        }

        validate_permission_bypass(
            harness_owner.allow_permission_bypass,
            auto_accept_permissions,
        )?;
        let usable = match owner {
            BotOwner::Team { team_id } => self
                .repo
                .harness_granted_to_team(harness_id, *team_id)
                .await
                .map_err(|err| BotError::Repo(err.into()))?,
            BotOwner::User { user_id } => self
                .repo
                .user_may_use_harness(harness_id, user_id)
                .await
                .map_err(|err| BotError::Repo(err.into()))?,
        };
        if !usable {
            return Err(BotError::Unauthorized);
        }
        Ok(Some(harness_owner))
    }

    async fn owner_for_agent_update(
        &self,
        caller: MacroUserIdStr<'static>,
        current: &Bot,
        requested_team_id: Option<Uuid>,
    ) -> Result<BotOwner, BotError> {
        match (current.owner.as_ref(), requested_team_id) {
            (Some(BotOwner::User { .. }), team_id) => {
                self.agent_owner_for_request(caller, team_id).await
            }
            (
                Some(BotOwner::Team {
                    team_id: current_team_id,
                }),
                Some(requested_team_id),
            ) if *current_team_id == requested_team_id => Ok(BotOwner::Team {
                team_id: requested_team_id,
            }),
            (Some(BotOwner::Team { .. }), None)
                if current.created_by.as_deref() == Some(caller.as_ref()) =>
            {
                Ok(BotOwner::User {
                    user_id: caller.as_ref().to_string(),
                })
            }
            _ => Err(BotError::Unauthorized),
        }
    }

    async fn ensure_manageable(
        &self,
        caller: MacroUserIdStr<'static>,
        bot_id: BotId,
    ) -> Result<Bot, BotError> {
        let bot = self
            .repo
            .get_bot(bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
            .ok_or_else(|| BotError::NotFound("bot not found".to_string()))?;

        if bot.kind == BotKind::System {
            return Err(BotError::Unauthorized);
        }

        let Some(owner) = &bot.owner else {
            return Err(BotError::Unauthorized);
        };

        match owner {
            BotOwner::User { user_id } if user_id == caller.as_ref() => Ok(bot),
            BotOwner::Team { team_id }
                if self
                    .repo
                    .user_has_team(caller, *team_id)
                    .await
                    .map_err(|err| BotError::Repo(err.into()))? =>
            {
                Ok(bot)
            }
            _ => Err(BotError::Unauthorized),
        }
    }

    /// Replace a manageable agent's configuration with `req`, `current` being
    /// the bot [`Self::ensure_manageable`] returned for it.
    async fn replace_agent(
        &self,
        caller: MacroUserIdStr<'static>,
        current: &Bot,
        req: UpdateAgentRequest,
    ) -> Result<Agent, BotError> {
        validate_update_agent_request(&req)?;
        if req.channel_scope == AgentChannelScope::Selected
            && !self
                .repo
                .user_has_channels(caller.clone(), &req.channel_ids)
                .await
                .map_err(|err| BotError::Repo(err.into()))?
        {
            return Err(BotError::Unauthorized);
        }

        let owner = self
            .owner_for_agent_update(caller.clone(), current, req.team_id)
            .await?;
        self.ensure_harness_usable(
            &owner,
            req.harness_id,
            req.auto_accept_permissions,
            Binding::Ordinary,
        )
        .await?;
        let requested_name = req.name.clone();
        let requested_handle = req.handle.clone();
        let requested_description = req.description.clone();
        let requested_avatar_url = req.avatar_url.clone();
        let ReplacedAgent {
            agent,
            mut previous_channel_ids,
        } = self
            .repo
            .update_agent(current.id, owner, req)
            .await
            .map_err(binding_error)?
            .ok_or_else(|| BotError::NotFound("agent not found".to_string()))?;

        self.publish_bot_event(&BotMacroEvent::updated(BotUpdatedMetadata {
            bot_id: agent.bot.id,
            owner: agent
                .bot
                .owner
                .clone()
                .expect("owned agent bot must have an owner"),
            actor_user_id: caller.clone(),
            name: Some(requested_name),
            handle: Some(requested_handle),
            description: requested_description,
            avatar_url: requested_avatar_url,
            updated_at: agent.bot.updated_at,
        }));
        // A channel kept is joined again, which changes when the bot joined it.
        previous_channel_ids.extend_from_slice(&agent.channel_ids);
        self.announce_bot_membership(&caller, previous_channel_ids)
            .await;

        Ok(agent)
    }

    async fn authenticate_candidate(
        &self,
        candidate: Option<BotTokenCandidate>,
    ) -> Result<ValidatedBotToken, BotError> {
        let Some(candidate) = candidate else {
            return Err(BotError::Unauthorized);
        };

        let now = Utc::now();
        if !token_candidate_is_valid(&candidate, &now) {
            return Err(BotError::Unauthorized);
        }

        let authenticated = ValidatedBotToken {
            bot: candidate.bot,
            token_id: candidate.token.id,
        };
        self.repo
            .mark_token_used(authenticated.token_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?;
        Ok(authenticated)
    }
}

/// Whether a bind is an API caller's or the control plane's binding of an
/// agent teammate's own coding agent to its computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Binding {
    Ordinary,
    TeammateCoder,
}

impl<R, B, T, C> BotServiceImpl<R, B, T, C>
where
    R: BotRepo,
    B: MacroEventBroker + Clone,
    T: HarnessTeamAgents,
    C: McpAppCatalog,
{
    async fn create_agent_as(
        &self,
        caller: MacroUserIdStr<'static>,
        req: CreateAgentRequest,
        binding: Binding,
    ) -> Result<Agent, BotError> {
        validate_agent_request(&req)?;

        reject_unknown_mcp_apps(&self.mcp_apps, &req.mcp, &[]).await?;
        if req.channel_scope == AgentChannelScope::Selected
            && !self
                .repo
                .user_has_channels(caller.clone(), &req.channel_ids)
                .await
                .map_err(|err| BotError::Repo(err.into()))?
        {
            return Err(BotError::Unauthorized);
        }

        let owner = self
            .agent_owner_for_request(caller.clone(), req.team_id)
            .await?;
        let harness = self
            .ensure_harness_usable(&owner, req.harness_id, req.auto_accept_permissions, binding)
            .await?;
        let mut req = req;
        // A Macro computer is a sandbox the team bought for its agents, so an
        // agent on one runs without asking unless the request says otherwise.
        if req.auto_accept_permissions.is_none()
            && harness.is_some_and(|facts| facts.on_computer && facts.allow_permission_bypass)
        {
            req.auto_accept_permissions = Some(true);
        }
        let created_by_user_id = caller.clone();
        let agent = self
            .repo
            .create_agent(owner, caller, req)
            .await
            .map_err(binding_error)?;

        self.publish_bot_event(&BotMacroEvent::created(BotCreatedMetadata {
            bot_id: agent.bot.id,
            kind: agent.bot.kind,
            owner: agent
                .bot
                .owner
                .clone()
                .expect("owned agent bot must have an owner"),
            name: agent.bot.name.clone(),
            handle: agent.bot.handle.clone(),
            description: agent.bot.description.clone(),
            avatar_url: agent.bot.avatar_url.clone(),
            created_by_user_id: created_by_user_id.clone(),
            channel_id: None,
            created_at: agent.bot.created_at,
        }));
        self.announce_bot_membership(&created_by_user_id, agent.channel_ids.clone())
            .await;

        Ok(agent)
    }
}

impl<R, B, T, C> TeammateCoders for BotServiceImpl<R, B, T, C>
where
    R: BotRepo,
    B: MacroEventBroker + Clone,
    T: HarnessTeamAgents,
    C: McpAppCatalog,
{
    async fn create_teammate_coder(
        &self,
        agent: MacroUserIdStr<'static>,
        req: CreateAgentRequest,
    ) -> Result<Agent, BotError> {
        self.create_agent_as(agent, req, Binding::TeammateCoder)
            .await
    }
}

impl<R, B, T, C> BotService for BotServiceImpl<R, B, T, C>
where
    R: BotRepo,
    B: MacroEventBroker + Clone,
    T: HarnessTeamAgents,
    C: McpAppCatalog,
{
    async fn create_agent(
        &self,
        caller: MacroUserIdStr<'static>,
        req: CreateAgentRequest,
    ) -> Result<Agent, BotError> {
        self.create_agent_as(caller, req, Binding::Ordinary).await
    }

    async fn update_agent(
        &self,
        caller: MacroUserIdStr<'static>,
        bot_id: BotId,
        req: UpdateAgentRequest,
    ) -> Result<Agent, BotError> {
        let current = self.ensure_manageable(caller.clone(), bot_id).await?;
        let existing = self
            .repo
            .get_agent(bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
            .ok_or_else(|| BotError::NotFound("agent not found".to_string()))?;
        validate_runtime(&req.harness, req.harness_id)?;
        validate_update_agent_request(&req)?;
        reject_unknown_mcp_apps(&self.mcp_apps, &req.mcp, existing.mcp.servers()).await?;
        self.replace_agent(caller, &current, req).await
    }

    async fn manageable_agent(
        &self,
        caller: MacroUserIdStr<'static>,
        bot_id: BotId,
    ) -> Result<Agent, BotError> {
        self.ensure_manageable(caller, bot_id).await?;
        self.repo
            .get_agent(bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
            .ok_or_else(|| BotError::NotFound("agent not found".to_string()))
    }

    async fn patch_agent(
        &self,
        caller: MacroUserIdStr<'static>,
        bot_id: BotId,
        req: PatchAgentRequest,
    ) -> Result<Agent, BotError> {
        let current = self.ensure_manageable(caller.clone(), bot_id).await?;
        let agent = self
            .repo
            .get_agent(bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
            .ok_or_else(|| BotError::NotFound("agent not found".to_string()))?;
        if let Some(selection) = &req.harness {
            validate_runtime(&selection.harness, selection.harness_id)?;
        }
        let update = req.apply_to(&agent);
        validate_update_agent_request(&update)?;
        reject_unknown_mcp_apps(&self.mcp_apps, &update.mcp, agent.mcp.servers()).await?;
        self.replace_agent(caller, &current, update).await
    }

    async fn list_agents(&self, caller: MacroUserIdStr<'static>) -> Result<Vec<Agent>, BotError> {
        self.repo
            .list_manageable_agents(caller)
            .await
            .map_err(|err| BotError::Repo(err.into()))
    }

    async fn create_bot(
        &self,
        caller: MacroUserIdStr<'static>,
        req: CreateBotRequest,
    ) -> Result<Bot, BotError> {
        validate_handle(&req.handle)?;
        let owner = self.owner_for_request(caller.clone(), req.team_id).await?;
        let created_by_user_id = caller.clone();

        let bot = self
            .repo
            .create_owned_bot(owner, caller, req)
            .await
            .map_err(|err| BotError::Repo(err.into()))?;

        self.publish_bot_event(&BotMacroEvent::created(BotCreatedMetadata {
            bot_id: bot.id,
            kind: bot.kind,
            owner: bot.owner.clone().expect("owned bot must have an owner"),
            name: bot.name.clone(),
            handle: bot.handle.clone(),
            description: bot.description.clone(),
            avatar_url: bot.avatar_url.clone(),
            created_by_user_id,
            channel_id: None,
            created_at: bot.created_at,
        }));

        Ok(bot)
    }

    async fn create_channel_scoped_bot(
        &self,
        caller: MacroUserIdStr<'static>,
        channel_id: Uuid,
        req: CreateChannelScopedBotRequest,
    ) -> Result<CreateChannelScopedBotResponse, BotError> {
        validate_handle(&req.handle)?;
        let owner = self.owner_for_request(caller.clone(), req.team_id).await?;
        let created_by_user_id = caller.clone();
        let generated_token = tokens::generate_token();
        let (bot, token) = self
            .repo
            .create_channel_scoped_bot(
                owner,
                caller,
                channel_id,
                HashedBotToken::from_raw(&generated_token),
                req,
            )
            .await
            .map_err(|err| BotError::Repo(err.into()))?;
        let bot_token = generated_token;

        self.publish_bot_event(&BotMacroEvent::created(BotCreatedMetadata {
            bot_id: bot.id,
            kind: bot.kind,
            owner: bot.owner.clone().expect("owned bot must have an owner"),
            name: bot.name.clone(),
            handle: bot.handle.clone(),
            description: bot.description.clone(),
            avatar_url: bot.avatar_url.clone(),
            created_by_user_id: created_by_user_id.clone(),
            channel_id: Some(channel_id),
            created_at: bot.created_at,
        }));
        self.announce_bot_membership(&created_by_user_id, vec![channel_id])
            .await;

        Ok(CreateChannelScopedBotResponse {
            bot,
            token,
            bot_token,
        })
    }

    async fn list_bots(&self, caller: MacroUserIdStr<'static>) -> Result<Vec<Bot>, BotError> {
        self.repo
            .list_manageable_bots(caller)
            .await
            .map_err(|err| BotError::Repo(err.into()))
    }

    async fn get_bot(
        &self,
        caller: MacroUserIdStr<'static>,
        bot_id: BotId,
    ) -> Result<Bot, BotError> {
        self.ensure_manageable(caller, bot_id).await
    }

    async fn get_owner_profiles(&self, ids: &[BotId]) -> Result<Vec<BotOwnerProfile>, BotError> {
        if ids.len() > MAX_BOT_OWNER_PROFILE_IDS {
            return Err(BotError::BadRequest(format!(
                "at most {MAX_BOT_OWNER_PROFILE_IDS} bot profile ids may be requested"
            )));
        }
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let found = self
            .repo
            .get_owner_profiles(ids)
            .await
            .map_err(|err| BotError::Repo(err.into()))?;
        let mut seen = std::collections::HashSet::new();
        Ok(ids
            .iter()
            .filter(|id| seen.insert(**id))
            .filter_map(|id| found.get(id).cloned())
            .collect())
    }

    async fn get_self(&self, bot_id: BotId) -> Result<Bot, BotError> {
        // A bot may always read itself; no manageability check.
        self.repo
            .get_bot(bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
            .ok_or_else(|| BotError::NotFound("bot not found".to_string()))
    }

    async fn patch_bot(
        &self,
        caller: MacroUserIdStr<'static>,
        bot_id: BotId,
        req: PatchBotRequest,
    ) -> Result<Bot, BotError> {
        self.ensure_manageable(caller.clone(), bot_id).await?;
        if let Some(handle) = &req.handle {
            validate_handle(handle)?;
        }
        let requested_name = req.name.clone();
        let requested_handle = req.handle.clone();
        let requested_description = req.description.clone();
        let requested_avatar_url = req.avatar_url.clone();
        let bot = self
            .repo
            .patch_bot(bot_id, req)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
            .ok_or_else(|| BotError::NotFound("bot not found".to_string()))?;

        self.publish_bot_event(&BotMacroEvent::updated(BotUpdatedMetadata {
            bot_id: bot.id,
            owner: bot.owner.clone().expect("owned bot must have an owner"),
            actor_user_id: caller,
            name: requested_name,
            handle: requested_handle,
            description: requested_description,
            avatar_url: requested_avatar_url,
            updated_at: bot.updated_at,
        }));

        Ok(bot)
    }

    async fn delete_bot(
        &self,
        caller: MacroUserIdStr<'static>,
        bot_id: BotId,
    ) -> Result<(), BotError> {
        let bot = self.ensure_manageable(caller.clone(), bot_id).await?;
        if let Some(BotOwner::Team { team_id }) = &bot.owner
            && bot.created_by.as_deref() != Some(caller.as_ref())
        {
            let allowed = if bot.has_agent {
                self.repo
                    .user_can_administer_team(caller.clone(), *team_id)
                    .await
            } else {
                self.repo.user_owns_team(caller.clone(), *team_id).await
            }
            .map_err(|err| BotError::Repo(err.into()))?;
            if !allowed {
                return Err(BotError::Unauthorized);
            }
        }
        let Some(left_channel_ids) = self
            .repo
            .delete_bot(bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
        else {
            return Err(BotError::NotFound("bot not found".to_string()));
        };

        self.publish_bot_event(&BotMacroEvent::deleted(BotDeletedMetadata {
            bot_id: bot.id,
            owner: bot.owner.expect("owned bot must have an owner"),
            actor_user_id: caller.clone(),
        }));
        self.announce_bot_membership(&caller, left_channel_ids)
            .await;

        Ok(())
    }

    async fn add_bot_to_channel(
        &self,
        access: EntityAccessReceipt<MemberParticipantRole>,
        bot_id: BotId,
    ) -> Result<(), BotError> {
        if access.entity().entity_type != EntityType::Channel {
            return Err(BotError::BadRequest(
                "channel access receipt required".to_string(),
            ));
        }
        let channel_id = Uuid::parse_str(&access.entity().entity_id)
            .map_err(|error| BotError::BadRequest(error.to_string()))?;
        let caller = access
            .get_authenticated_user()
            .cloned()
            .map_err(|_| BotError::Unauthorized)?;
        self.ensure_manageable(caller.clone(), bot_id).await?;
        self.repo
            .add_bot_to_channel(channel_id, bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?;
        self.announce_bot_membership(&caller, vec![channel_id])
            .await;
        Ok(())
    }

    async fn remove_bot_from_channel(
        &self,
        caller: MacroUserIdStr<'static>,
        channel_id: Uuid,
        bot_id: BotId,
    ) -> Result<(), BotError> {
        self.ensure_manageable(caller.clone(), bot_id).await?;
        if !self
            .repo
            .remove_bot_from_channel(channel_id, bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
        {
            return Err(BotError::NotFound("channel bot not found".to_string()));
        }
        self.announce_bot_membership(&caller, vec![channel_id])
            .await;
        Ok(())
    }

    async fn list_bot_channels(
        &self,
        caller: BotChannelListCaller,
        bot_id: BotId,
    ) -> Result<Vec<BotChannel>, BotError> {
        match caller {
            BotChannelListCaller::User(user_id) => {
                self.ensure_manageable(user_id, bot_id).await?;
            }
            BotChannelListCaller::Bot(caller_id) if caller_id == bot_id => {}
            BotChannelListCaller::Internal => {}
            BotChannelListCaller::Bot(_) => {
                return Err(BotError::Unauthorized);
            }
        }
        self.repo
            .list_bot_channels(bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))
    }

    async fn list_channel_bots(&self, channel_id: Uuid) -> Result<Vec<Bot>, BotError> {
        self.repo
            .list_channel_bots(channel_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))
    }

    async fn create_token(
        &self,
        caller: MacroUserIdStr<'static>,
        bot_id: BotId,
        req: CreateBotTokenRequest,
    ) -> Result<super::models::CreateBotTokenResponse, BotError> {
        self.ensure_manageable(caller, bot_id).await?;
        let generated_token = tokens::generate_token();
        let token = self
            .repo
            .create_token(bot_id, HashedBotToken::from_raw(&generated_token), req)
            .await
            .map_err(|err| BotError::Repo(err.into()))?;

        Ok(super::models::CreateBotTokenResponse {
            token,
            bearer_token: generated_token,
        })
    }

    async fn list_tokens(
        &self,
        caller: MacroUserIdStr<'static>,
        bot_id: BotId,
    ) -> Result<Vec<BotToken>, BotError> {
        self.ensure_manageable(caller, bot_id).await?;
        self.repo
            .list_tokens(bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))
    }

    async fn revoke_token(
        &self,
        caller: MacroUserIdStr<'static>,
        bot_id: BotId,
        token_id: Uuid,
    ) -> Result<(), BotError> {
        self.ensure_manageable(caller, bot_id).await?;
        if self
            .repo
            .revoke_token(bot_id, token_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
        {
            Ok(())
        } else {
            Err(BotError::NotFound("token not found".to_string()))
        }
    }

    async fn ensure_bot_in_channel(&self, bot_id: BotId, channel_id: Uuid) -> Result<(), BotError> {
        // A direct agent conversation is answered the same as a channel the
        // bot is not in, so the answer does not tell which channels are one.
        if self
            .repo
            .bot_may_post_in_channel(channel_id, bot_id)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
        {
            Ok(())
        } else {
            Err(BotError::Unauthorized)
        }
    }

    async fn channel_message_access(
        &self,
        bot_id: BotId,
        channel_id: Uuid,
    ) -> Result<EntityAccessReceipt<messages::domain::service::MessageWrite>, BotError> {
        self.ensure_bot_in_channel(bot_id, channel_id).await?;
        EntityAccessReceipt::try_new_bot(
            bot_id.into_storage_id(),
            BotReceiptScope::Channel { channel_id },
            Entity {
                entity_id: channel_id.to_string(),
                entity_type: EntityType::Channel,
            },
            EntityPermission::ChannelRole {
                role: ParticipantRole::Member,
            },
        )
        .map_err(|_| BotError::Unauthorized)
    }

    async fn authenticate_token(&self, token: &str) -> Result<AuthenticatedBot, BotError> {
        let candidate = self
            .repo
            .token_candidate(token)
            .await
            .map_err(|err| BotError::Repo(err.into()))?;
        Ok(self.authenticate_candidate(candidate).await?.bot)
    }

    async fn authenticate_channel_token(
        &self,
        channel_id: Uuid,
        token: &str,
    ) -> Result<AuthenticatedBot, BotError> {
        let candidate = self
            .repo
            .channel_token_candidate(channel_id, token)
            .await
            .map_err(|err| BotError::Repo(err.into()))?;
        Ok(self.authenticate_candidate(candidate).await?.bot)
    }
}

/// Refuse a selected MCP app the connector catalog does not list.
///
/// Slugs already stored on the agent are left alone, so editing instructions
/// does not depend on the directory staying reachable. A newly named slug
/// that the directory rejects is a bad request; a directory that cannot be
/// asked fails the write rather than storing the slug unverified.
async fn reject_unknown_mcp_apps<C: McpAppCatalog>(
    catalog: &C,
    mcp: &AgentMcpServers,
    already: &[AgentMcpServer],
) -> Result<(), BotError> {
    for server in mcp.servers() {
        if already.iter().any(|kept| kept.app_slug == server.app_slug) {
            continue;
        }
        if !catalog.is_connectable_app(&server.app_slug).await? {
            return Err(BotError::BadRequest(format!(
                "MCP server slug {:?} is not a Pipedream app",
                server.app_slug
            )));
        }
    }
    Ok(())
}

/// A persona cannot override its harness operator's permission policy.
/// A failed agent write, as a bad request when its harness was deleted while
/// it was being bound.
fn binding_error(err: impl Into<anyhow::Error>) -> BotError {
    let err = err.into();
    if err.is::<HarnessRemoved>() {
        return BotError::BadRequest(HarnessRemoved.to_string());
    }
    BotError::Repo(err)
}

fn validate_permission_bypass(allowed: bool, requested: Option<bool>) -> Result<(), BotError> {
    if requested == Some(true) && !allowed {
        return Err(BotError::BadRequest(
            "this harness requires permission prompts".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod test;

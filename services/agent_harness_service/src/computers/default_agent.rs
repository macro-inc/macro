//! The team coding agent a Macro computer comes with: created once, when the
//! computer first becomes ready, through the bots service as its buyer, and
//! deleted with every other agent on the computer when it goes away.

use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;

use harness_id::HarnessId;
use hosted_runtimes_core::ports::DefaultAgent;
use macro_db_client::user::get_user_name::get_user_names;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;
use {
    bots_core::models::AgentChannelScope, bots_core::models::AgentMcpServers,
    bots_core::models::CreateAgentRequest,
};
use {
    bots_core::ports::BotError, bots_core::ports::BotService,
    bots_core::ports::HarnessAgentDeletion, bots_core::ports::HarnessAssignments,
};

/// Bots' handle limit.
const MAX_HANDLE_LENGTH: usize = 64;
/// Claude Code's own model choice, as macrod lists it first.
pub(crate) const DEFAULT_MODEL: &str = "default";

/// The name a computer's agent gets when its buyer has no first name.
const FALLBACK_NAME: &str = "Agent";

/// The computer an agent is created for.
#[derive(Debug, Clone)]
pub struct DefaultAgentRequest {
    pub team_id: Uuid,
    pub buyer: MacroUserIdStr<'static>,
    pub harness_id: HarnessId,
}

#[derive(Debug, thiserror::Error)]
pub enum DefaultAgentError {
    #[error(transparent)]
    Bots(#[from] BotError),
    #[error("could not read the harness's agents")]
    Assignments(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("could not read the buyer's name")]
    BuyerName(#[source] anyhow::Error),
}

/// Object-safe so `HostedHarnesses` stays one concrete type.
pub trait DefaultAgents: Send + Sync + 'static {
    fn create(
        &self,
        request: DefaultAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DefaultAgent, DefaultAgentError>> + Send + '_>>;

    /// Delete every agent bound to the harness of a computer going away, on
    /// behalf of `buyer`.
    fn delete_bound(
        &self,
        buyer: MacroUserIdStr<'static>,
        harness_id: HarnessId,
    ) -> Pin<Box<dyn Future<Output = Result<usize, DefaultAgentError>> + Send + '_>>;
}

/// [`DefaultAgents`] over the bots crate; the buyer's first name, which
/// names the agent, comes from their profile in `pool`.
pub struct BotDefaultAgents<Service, Assignments> {
    bots: Service,
    assignments: Assignments,
    pool: PgPool,
}

impl<Service, Assignments> BotDefaultAgents<Service, Assignments> {
    pub fn new(bots: Service, assignments: Assignments, pool: PgPool) -> Self {
        Self {
            bots,
            assignments,
            pool,
        }
    }
}

/// "<first name>'s Agent", or [`FALLBACK_NAME`] without a usable first name.
fn agent_name(first_name: Option<&str>) -> String {
    match first_name.map(str::trim) {
        Some(first) if !first.is_empty() && first != "N/A" => format!("{first}'s Agent"),
        _ => FALLBACK_NAME.to_owned(),
    }
}

impl<Service, Assignments> BotDefaultAgents<Service, Assignments>
where
    Service: BotService,
    Assignments: HarnessAssignments + Send + Sync + 'static,
{
    async fn create_agent(
        &self,
        request: DefaultAgentRequest,
    ) -> Result<DefaultAgent, DefaultAgentError> {
        let bound = self
            .assignments
            .bots_on_harness(request.harness_id)
            .await
            .map_err(|error| DefaultAgentError::Assignments(Box::new(error)))?;
        if !bound.is_empty() {
            return Ok(DefaultAgent::AlreadyBound);
        }

        let profile = get_user_names(&self.pool, &vec![request.buyer.as_ref().to_owned()])
            .await
            .map_err(DefaultAgentError::BuyerName)?;
        let first_name = profile
            .first()
            .and_then(|profile| profile.first_name.as_deref());
        let name = agent_name(first_name);
        let taken: HashSet<String> = self
            .bots
            .list_agents(request.buyer.clone())
            .await?
            .into_iter()
            .map(|agent| agent.bot.handle)
            .collect();
        let handle = unique_handle(&name, &taken);

        // The same defaults the Agents settings editor starts a macrod
        // coding agent with. The permission choice is left to bots, which
        // has an agent on a Macro computer run without asking.
        let agent = self
            .bots
            .create_agent(
                request.buyer,
                CreateAgentRequest {
                    team_id: Some(request.team_id),
                    harness_id: Some(request.harness_id),
                    name,
                    handle,
                    description: None,
                    avatar_url: None,
                    instructions: String::new(),
                    harness: harness_id::MACROD_HARNESS_SLUG.to_owned(),
                    default_model: DEFAULT_MODEL.to_owned(),
                    channel_scope: AgentChannelScope::All,
                    channel_ids: Vec::new(),
                    mcp: AgentMcpServers::default(),
                    auto_accept_permissions: None,
                    is_coding: true,
                },
            )
            .await?;
        Ok(DefaultAgent::Created {
            agent_id: agent.bot.id,
        })
    }
}

impl<Service, Assignments> DefaultAgents for BotDefaultAgents<Service, Assignments>
where
    Service: BotService + HarnessAgentDeletion,
    Assignments: HarnessAssignments + Send + Sync + 'static,
    Assignments::Err: 'static,
{
    fn create(
        &self,
        request: DefaultAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DefaultAgent, DefaultAgentError>> + Send + '_>> {
        Box::pin(self.create_agent(request))
    }

    fn delete_bound(
        &self,
        buyer: MacroUserIdStr<'static>,
        harness_id: HarnessId,
    ) -> Pin<Box<dyn Future<Output = Result<usize, DefaultAgentError>> + Send + '_>> {
        Box::pin(async move { Ok(self.bots.delete_harness_agents(buyer, harness_id).await?) })
    }
}

/// The settings editor's slug of `name` (lowercase; runs of anything else
/// become `-`), suffixed `-2`, `-3`, … past handles the buyer already sees.
pub(crate) fn unique_handle(name: &str, taken: &HashSet<String>) -> String {
    let mut slug = String::new();
    for character in name.to_lowercase().chars() {
        if character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || character == '_'
            || character == '-'
        {
            slug.push(character);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "agent" } else { slug };

    let mut suffix = 1;
    loop {
        let ending = if suffix == 1 {
            String::new()
        } else {
            format!("-{suffix}")
        };
        let mut base = slug.to_owned();
        base.truncate(MAX_HANDLE_LENGTH - ending.len());
        let handle = format!("{}{ending}", base.trim_end_matches('-'));
        if !taken.contains(&handle) {
            return handle;
        }
        suffix += 1;
    }
}

#[cfg(test)]
mod test;

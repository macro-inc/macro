//! The agent teammates service.

use std::collections::BTreeMap;

use entity_access::domain::models::{
    AdminTeamRole, EntityAccessReceipt, MemberTeamRole, RequiredPermission,
};
use feature_flags::FeatureFlags;
use hosted_runtimes::domain::{
    agent::{AgentEnrollment, AgentEnrollmentError, AgentEnv, AgentEnvKey},
    enrollment::EnrollmentGeneration,
};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument as _;
use uuid::Uuid;

use super::models::{
    AGENT_EMAIL_DOMAIN, AgentName, AgentReady, BuyAgentComputer, ComputerId, ComputerPurchase,
    ComputerState, CreateTeamAgent, CreatedAccount, MAX_PROFILE_CHARS, NewAgentAccount,
    PersonaSeed, PurchaseKey, TeamAgent, TeamAgentError, TeamAgentInvite, TeamAgentRecord,
    TeamAgentStatus, TeamAgents,
};
use super::ports::{
    AgentApiKeys, AgentConnections, AgentMailboxes, AgentReadyNotices, AgentRepos, Computers,
    EnrollmentEnvironment, TeamAgentRepository, TeamAgentService, TeamMembership,
};
use super::voice::AgentVoice;

mod removal;
#[cfg(test)]
mod test;

/// The PostHog flag for agent teammates, shared with the web app. Off, or
/// unreadable, means no agent teammates for that admin.
pub use agent_credentials::AGENT_TEAMMATES_FLAG;

/// Variables the brain reads from its enrollment, besides the addresses an
/// [`EnrollmentEnvironment`] supplies.
pub mod env_keys {
    /// The agent's Macro API key: the credential every Macro call uses.
    pub const API_KEY: &str = "MACRO_API_KEY";
    /// The agent's Macro user id.
    pub const AGENT_USER_ID: &str = "MACRO_AGENT_USER_ID";
    /// The agent's display name; its workspace commits carry it.
    pub const AGENT_NAME: &str = "MACRO_AGENT_NAME";
    /// The agent's team.
    pub const TEAM_ID: &str = "MACRO_TEAM_ID";
    /// The computer the brain runs on.
    pub const COMPUTER_ID: &str = "MACRO_COMPUTER_ID";
    /// The workspace repository's clone URL, without credentials.
    pub const REPO_URL: &str = "MACRO_REPO_URL";
    /// The workspace repository token (HTTP Basic password).
    pub const REPO_TOKEN: &str = "MACRO_REPO_TOKEN";
    /// The token Claude calls through Macro's Anthropic gateway with: the
    /// agent's API key, so usage is attributed to it.
    pub const ANTHROPIC_AUTH_TOKEN: &str = "ANTHROPIC_AUTH_TOKEN";
}

/// The agent teammates service, over its ports.
pub struct TeamAgentServiceImpl<
    Repository,
    Membership,
    ApiKeys,
    Repos,
    Computer,
    Creators,
    Flags,
    Notices,
    Mailboxes,
    Connections,
> {
    repository: Repository,
    membership: Membership,
    api_keys: ApiKeys,
    repos: Repos,
    computers: Computer,
    /// Whose rollout each agent follows, for its enrollment.
    creators: Creators,
    flags: Option<Flags>,
    /// Tells an agent's inviter when the agent first comes online.
    notices: Notices,
    /// The agent's email mailbox, deleted when the agent is removed.
    mailboxes: Mailboxes,
    /// The agent's connected apps, revoked when the agent is removed.
    connections: Connections,
    environment: Box<dyn EnrollmentEnvironment>,
}

impl<
    Repository,
    Membership,
    ApiKeys,
    Repos,
    Computer,
    Creators,
    Flags,
    Notices,
    Mailboxes,
    Connections,
>
    TeamAgentServiceImpl<
        Repository,
        Membership,
        ApiKeys,
        Repos,
        Computer,
        Creators,
        Flags,
        Notices,
        Mailboxes,
        Connections,
    >
{
    /// Build the service. Without `flags`, agent teammates stay off.
    #[expect(
        clippy::too_many_arguments,
        reason = "each argument is a separate port the service runs on; bundling them only moves the list"
    )]
    pub fn new(
        repository: Repository,
        membership: Membership,
        api_keys: ApiKeys,
        repos: Repos,
        computers: Computer,
        creators: Creators,
        flags: Option<Flags>,
        notices: Notices,
        mailboxes: Mailboxes,
        connections: Connections,
        environment: impl EnrollmentEnvironment,
    ) -> Self {
        Self {
            repository,
            membership,
            api_keys,
            repos,
            computers,
            creators,
            flags,
            notices,
            mailboxes,
            connections,
            environment: Box::new(environment),
        }
    }
}

/// Lowercase ASCII letters and digits of `name`, joined by `-`, at most 24
/// characters; `agent` when nothing is left.
fn slug(name: &str) -> String {
    let mut slug = String::new();
    for word in name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        if !slug.is_empty() {
            slug.push('-');
        }
        slug.push_str(&word.to_ascii_lowercase());
    }
    slug.truncate(24);
    let slug = slug.trim_end_matches('-').to_owned();
    if slug.is_empty() {
        "agent".to_owned()
    } else {
        slug
    }
}

fn validate(request: CreateTeamAgent) -> Result<TeamAgentInvite, TeamAgentError> {
    let name = AgentName::try_new(&request.name)?;
    let purchase_key = PurchaseKey::try_new(request.purchase_key)
        .map_err(|_| TeamAgentError::InvalidPurchaseKey)?;
    let job_description = request.job_description.trim().to_owned();
    let personality = request.personality.trim().to_owned();
    for profile in [&job_description, &personality] {
        // Empty is fine: an agent invited by name only asks its owner what to take on.
        if profile.chars().count() > MAX_PROFILE_CHARS {
            return Err(TeamAgentError::InvalidProfile);
        }
    }
    if let Some(avatar) = &request.avatar_url
        && !avatar.starts_with("https://")
    {
        return Err(TeamAgentError::InvalidAvatar);
    }
    Ok(TeamAgentInvite {
        purchase_key,
        name,
        job_description,
        personality,
        size: request.size,
        avatar_url: request.avatar_url,
        voice: request.voice,
    })
}

fn team_id<Permission: RequiredPermission>(
    receipt: &EntityAccessReceipt<Permission>,
) -> Result<Uuid, TeamAgentError> {
    Uuid::parse_str(&receipt.entity().entity_id).map_err(TeamAgentError::internal)
}

fn acting_user<Permission: RequiredPermission>(
    receipt: &EntityAccessReceipt<Permission>,
) -> Result<MacroUserIdStr<'static>, TeamAgentError> {
    receipt
        .acting_user_id()
        .cloned()
        .ok_or(TeamAgentError::NotEnabled)
}

/// The agent teammates rollout for `caller`. Fails closed: no flag provider,
/// a failed load or the flag off all refuse.
pub(crate) async fn ensure_enabled<Flags: FeatureFlags>(
    flags: Option<&Flags>,
    caller: &MacroUserIdStr<'_>,
) -> Result<(), TeamAgentError> {
    let Some(flags) = flags else {
        return Err(TeamAgentError::NotEnabled);
    };
    let enabled = flags
        .load(caller)
        .await
        .inspect_err(|error| {
            tracing::warn!(error = ?error, "could not load feature flags; agent teammates stay off");
        })
        .is_ok_and(|snapshot| snapshot.is_enabled(AGENT_TEAMMATES_FLAG));
    if enabled {
        Ok(())
    } else {
        Err(TeamAgentError::NotEnabled)
    }
}

fn env_entry(
    values: &mut BTreeMap<AgentEnvKey, String>,
    key: &str,
    value: String,
) -> Result<(), AgentEnrollmentError> {
    let key = AgentEnvKey::new(key).map_err(|_| AgentEnrollmentError::IssuanceFailed)?;
    values.insert(key, value);
    Ok(())
}

/// What [`TeamAgentServiceImpl::prepare`] led to.
enum Prepared {
    /// A new account, not on the team yet.
    New(MacroUserIdStr<'static>, PersonaSeed),
    /// The invite's purchase key already made this agent.
    Repeat(TeamAgentRecord),
}

/// The agent an invite answers with, and whether this request made it.
enum InviteOutcome {
    Created(TeamAgent),
    /// A repeat of an invite the same purchase key already made.
    Repeated(TeamAgent),
}

/// What a failed invite must take back, newest first.
#[derive(Default)]
struct Undo {
    account: Option<MacroUserIdStr<'static>>,
    joined_team: bool,
    repo: bool,
    /// The purchase started: its computer may have been handed the agent's
    /// credentials (key, mailbox) before the charge settled.
    credentials: bool,
}

impl<
    Repository,
    Membership,
    ApiKeys,
    Repos,
    Computer,
    Creators,
    Flags,
    Notices,
    Mailboxes,
    Connections,
>
    TeamAgentServiceImpl<
        Repository,
        Membership,
        ApiKeys,
        Repos,
        Computer,
        Creators,
        Flags,
        Notices,
        Mailboxes,
        Connections,
    >
where
    Repository: TeamAgentRepository,
    Membership: TeamMembership,
    ApiKeys: AgentApiKeys,
    Repos: AgentRepos,
    Computer: Computers,
    Notices: AgentReadyNotices,
    Creators: agent_credentials::AgentCreators + 'static,
    Flags: FeatureFlags + 'static,
    Mailboxes: AgentMailboxes,
    Connections: AgentConnections,
{
    #[tracing::instrument(name = "team_agents.ensure_enabled", skip_all, err)]
    async fn ensure_enabled(&self, caller: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        ensure_enabled(self.flags.as_ref(), caller).await
    }

    /// The receipt team's agent, or `NotFound`.
    async fn team_record(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<TeamAgentRecord, TeamAgentError> {
        let team_id = team_id(receipt)?;
        self.repository
            .get(agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|record| record.team_id == team_id)
            .ok_or(TeamAgentError::NotFound)
    }

    #[tracing::instrument(
        name = "team_agents.invite.undo",
        skip_all,
        fields(repo = undo.repo, joined_team = undo.joined_team)
    )]
    async fn undo(&self, receipt: EntityAccessReceipt<AdminTeamRole>, undo: Undo) {
        let Some(agent) = &undo.account else {
            return;
        };
        if undo.credentials {
            let _ = self.api_keys.revoke_all(agent).await.inspect_err(|error| {
                tracing::error!(error = ?error, "could not revoke a partly invited agent's keys");
            });
            self.release_mailbox(agent).await;
        }
        if undo.repo {
            let _ = self.repos.delete(agent).await.inspect_err(|error| {
                tracing::error!(error = ?error, "could not delete a partly invited agent's repository");
            });
        }
        if undo.joined_team {
            let _ = self
                .membership
                .undo_add_agent(receipt, agent)
                .await
                .inspect_err(|error| {
                    tracing::error!(error = ?error, "could not take a partly invited agent off its team");
                });
        }
        let _ = self
            .repository
            .delete_account(agent)
            .await
            .inspect_err(|error| {
                tracing::error!(error = ?error, "could not delete a partly invited agent's account");
            });
    }

    /// Keep an agent whose computer's charge was refused: revoke the API key
    /// and void the repo token it may hold (its computer was handed them
    /// before the charge settled), and keep its account, seat, DM, mailbox
    /// and repository for a team admin to buy it a computer again
    /// ([`TeamAgentService::buy_computer`]). An agent bought a new computer
    /// since is left alone, so a late hold never revokes its new credentials.
    #[tracing::instrument(
        name = "team_agents.hold_declined",
        skip_all,
        fields(team_id = %team_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref()), outcome = tracing::field::Empty),
        err
    )]
    pub async fn hold_declined(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        let Some(record) = self
            .repository
            .get(agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|record| record.team_id == team_id)
        else {
            tracing::Span::current().record("outcome", "gone");
            return Ok(());
        };
        let declined = match self
            .computers
            .computer_for_agent(team_id, &record.user_id)
            .await?
        {
            Some(computer_id) => {
                self.computers.state(team_id, computer_id).await? == ComputerState::PaymentDeclined
            }
            None => false,
        };
        if !declined {
            tracing::Span::current().record("outcome", "moved_on");
            return Ok(());
        }
        self.api_keys.revoke_all(&record.user_id).await?;
        // A new token voids the one the released computer held; the repo
        // and its history stay.
        self.repos
            .create(&record.user_id, team_id, &record.persona_seed)
            .await?;
        tracing::Span::current().record("outcome", "held");
        Ok(())
    }

    /// The agent's account, recorded in `undo`; the rest of the invite runs
    /// in [`Self::join_and_buy`] beside [`Self::seed_repo`].
    async fn prepare(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
        created_by: &MacroUserIdStr<'static>,
        request: &TeamAgentInvite,
        undo: &mut Undo,
    ) -> Result<Prepared, TeamAgentError> {
        let team_id = team_id(receipt)?;
        // A short suffix keeps two agents with the same name apart.
        let suffix: String = Uuid::now_v7()
            .simple()
            .to_string()
            .chars()
            .rev()
            .take(6)
            .collect();
        let email = format!(
            "{}-{suffix}@{AGENT_EMAIL_DOMAIN}",
            slug(request.name.as_str())
        );
        let user_id = MacroUserIdStr::parse_from_str(&format!("macro|{email}"))
            .map_err(|_| TeamAgentError::InvalidName)?
            .into_owned();
        tracing::Span::current().record(
            "agent_user_id",
            tracing::field::display(agent_credentials::telemetry_id(user_id.as_ref())),
        );
        let seed = PersonaSeed {
            creator_id: Some(created_by.clone()),
            name: request.name.as_str().to_owned(),
            job_description: request.job_description.clone(),
            personality: request.personality.clone(),
            voice: request.voice.clone(),
        };

        let created = self
            .repository
            .create_account(&NewAgentAccount {
                user_id: user_id.clone(),
                email,
                team_id,
                created_by: created_by.clone(),
                name: request.name.clone(),
                avatar_url: request.avatar_url.clone(),
                persona_seed: seed.clone(),
                purchase_key: request.purchase_key.clone(),
            })
            .await
            .map_err(TeamAgentError::internal)?;
        if let CreatedAccount::AlreadyInvited(record) = created {
            tracing::Span::current().record(
                "agent_user_id",
                tracing::field::display(agent_credentials::telemetry_id(record.user_id.as_ref())),
            );
            return Ok(Prepared::Repeat(*record));
        }
        undo.account = Some(user_id.clone());
        Ok(Prepared::New(user_id, seed))
    }

    /// The invite behind [`TeamAgentService::create`], which records its outcome.
    async fn invite(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        request: CreateTeamAgent,
    ) -> Result<InviteOutcome, TeamAgentError> {
        let created_by = acting_user(&receipt)?;
        self.ensure_enabled(&created_by).await?;
        let request = validate(request)?;
        let team_id = team_id(&receipt)?;
        // A buyer the computers rollout doesn't include is refused before an
        // account, seat or repository exists to take back.
        self.computers.require_purchase_rollout(&created_by).await?;

        let mut undo = Undo::default();
        let (user_id, seed) = match self
            .prepare(&receipt, &created_by, &request, &mut undo)
            .await
        {
            Ok(Prepared::New(user_id, seed)) => (user_id, seed),
            Ok(Prepared::Repeat(record)) => {
                return self
                    .repeated_invite(record)
                    .await
                    .map(InviteOutcome::Repeated);
            }
            Err(error) => {
                self.undo(receipt, undo).await;
                return Err(error);
            }
        };

        let purchase = ComputerPurchase {
            purchase_key: request.purchase_key.clone(),
            team_id,
            created_by: created_by.clone(),
            agent: user_id.clone(),
            size: request.size,
            name: request.name.clone(),
        };
        // The computer is handed the agent's credentials as soon as it
        // connects, without waiting for the charge, so a failed purchase
        // must revoke them too.
        undo.credentials = true;
        // Marked first: a create whose answer is lost may still have made
        // the repo, and deleting a missing one is a no-op.
        undo.repo = true;
        let ((), bought) = futures::join!(
            self.seed_repo(&user_id, team_id, &seed),
            self.join_and_buy(&receipt, &user_id, purchase, &mut undo),
        );
        let computer_id = match bought {
            Ok(computer_id) => computer_id,
            Err(error) => {
                // A refused or failed purchase charged nothing (hosted_runtimes
                // keeps an unknown outcome as a pending computer instead).
                self.undo(receipt, undo).await;
                return Err(error);
            }
        };
        tracing::Span::current().record("computer_id", tracing::field::display(computer_id));

        Ok(InviteOutcome::Created(TeamAgent {
            user_id,
            team_id,
            name: seed.name,
            job_description: seed.job_description,
            personality: seed.personality,
            created_by: Some(created_by),
            computer_id: Some(computer_id),
            status: TeamAgentStatus::Provisioning,
            created_at: chrono::Utc::now(),
        }))
    }

    /// Put the agent on the team and buy its computer, recording the join
    /// in `undo`.
    async fn join_and_buy(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'static>,
        purchase: ComputerPurchase,
        undo: &mut Undo,
    ) -> Result<ComputerId, TeamAgentError> {
        self.membership.add_agent(receipt.clone(), agent).await?;
        undo.joined_team = true;
        self.computers.purchase(purchase).await
    }

    /// Create the agent's repository ahead of its enrollment, beside the
    /// rest of the invite, without a token ([`AgentRepos::seed`]): the
    /// computer may enroll before this answers, and enrollment's token must
    /// stay the live one. Best effort: enrollment creates a missing repo,
    /// so a failure here only moves that work onto the agent's start.
    async fn seed_repo(&self, agent: &MacroUserIdStr<'_>, team_id: Uuid, seed: &PersonaSeed) {
        let seed_span = tracing::info_span!(
            "team_agents.invite.repo_seed",
            outcome = tracing::field::Empty,
            otel.status_code = tracing::field::Empty,
        );
        let seeded = self
            .repos
            .seed(agent, team_id, seed)
            .instrument(seed_span.clone())
            .await;
        match seeded {
            Ok(()) => {
                seed_span.record("outcome", "ok");
            }
            Err(error) => {
                seed_span.record("outcome", "error");
                seed_span.record("otel.status_code", "ERROR");
                tracing::warn!(parent: &seed_span, error = ?error,
                    "could not create the agent's repository; its enrollment creates it");
            }
        }
    }

    /// A repeat of an invite (a double click, or a retry after a lost
    /// answer) answers with the agent the first request made, and changes
    /// nothing: the first request owns the setup and its undo. Until that
    /// one has bought the computer (a purchase still confirming counts), the
    /// agent may yet be taken back, so the repeat is refused.
    async fn repeated_invite(&self, record: TeamAgentRecord) -> Result<TeamAgent, TeamAgentError> {
        let agent = self.team_agent(record).await?;
        let Some(computer_id) = agent.computer_id else {
            return Err(TeamAgentError::InviteInProgress);
        };
        tracing::Span::current().record("computer_id", tracing::field::display(computer_id));
        Ok(agent)
    }

    /// Whether the agent's computer was released, e.g. by a declined charge
    /// after its agent was handed over; it must get no credentials.
    async fn released(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<bool, AgentEnrollmentError> {
        let state = self
            .computers
            .state(team_id, computer_id)
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not read the agent's computer");
                AgentEnrollmentError::IssuanceFailed
            })?;
        Ok(matches!(
            state,
            ComputerState::Released | ComputerState::PaymentDeclined
        ))
    }

    async fn team_agent(&self, record: TeamAgentRecord) -> Result<TeamAgent, TeamAgentError> {
        let computer_id = self
            .computers
            .computer_for_agent(record.team_id, &record.user_id)
            .await?;
        let status = match computer_id {
            Some(computer_id) => TeamAgentStatus::of(
                self.computers.state(record.team_id, computer_id).await?,
                record.first_online_at.is_some(),
            ),
            // The account exists and its purchase hasn't completed.
            None => TeamAgentStatus::without_computer(record.created_at, chrono::Utc::now()),
        };
        Ok(TeamAgent {
            user_id: record.user_id,
            team_id: record.team_id,
            name: record.persona_seed.name,
            job_description: record.persona_seed.job_description,
            personality: record.persona_seed.personality,
            created_by: record.created_by,
            computer_id,
            status,
            created_at: record.created_at,
        })
    }
}

impl<
    Repository,
    Membership,
    ApiKeys,
    Repos,
    Computer,
    Creators,
    Flags,
    Notices,
    Mailboxes,
    Connections,
> TeamAgentService
    for TeamAgentServiceImpl<
        Repository,
        Membership,
        ApiKeys,
        Repos,
        Computer,
        Creators,
        Flags,
        Notices,
        Mailboxes,
        Connections,
    >
where
    Repository: TeamAgentRepository,
    Membership: TeamMembership,
    ApiKeys: AgentApiKeys,
    Repos: AgentRepos,
    Computer: Computers,
    Notices: AgentReadyNotices,
    Creators: agent_credentials::AgentCreators + 'static,
    Flags: FeatureFlags + 'static,
    Mailboxes: AgentMailboxes,
    Connections: AgentConnections,
{
    #[tracing::instrument(
        name = "team_agents.create",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = tracing::field::Empty, computer_id = tracing::field::Empty, outcome = tracing::field::Empty),
        err
    )]
    async fn create(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        request: CreateTeamAgent,
    ) -> Result<TeamAgent, TeamAgentError> {
        // `created`, `repeated`, or the refusal's kind (`no_room`,
        // `computer_unavailable`, ...), so a slow or failed
        // invite can be filtered without logs.
        let created = self.invite(receipt, request).await;
        let outcome = match &created {
            Ok(InviteOutcome::Created(_)) => "created",
            Ok(InviteOutcome::Repeated(_)) => "repeated",
            Err(error) => error.into(),
        };
        tracing::Span::current().record("outcome", outcome);
        created.map(|outcome| match outcome {
            InviteOutcome::Created(agent) | InviteOutcome::Repeated(agent) => agent,
        })
    }

    #[tracing::instrument(
        name = "team_agents.buy_computer",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref()), computer_id = tracing::field::Empty),
        err
    )]
    async fn buy_computer(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        request: BuyAgentComputer,
    ) -> Result<TeamAgent, TeamAgentError> {
        let created_by = acting_user(&receipt)?;
        self.ensure_enabled(&created_by).await?;
        let purchase_key = PurchaseKey::try_new(request.purchase_key)
            .map_err(|_| TeamAgentError::InvalidPurchaseKey)?;
        let record = self.team_record(&receipt, agent).await?;
        let team_id = record.team_id;
        self.computers.require_purchase_rollout(&created_by).await?;
        let Some(current) = self
            .computers
            .computer_for_agent(team_id, &record.user_id)
            .await?
        else {
            // Every agent keeps a link to its last computer.
            return Err(TeamAgentError::HasComputer);
        };
        let size = match self.computers.state(team_id, current).await? {
            // Its purchase is under way: this request's, answered once and
            // retried, or another one's.
            ComputerState::Purchasing => return self.team_agent(record).await,
            ComputerState::PaymentDeclined => match request.size {
                Some(size) => size,
                None => self.computers.details(team_id, current).await?.size,
            },
            // A retry of this request after its answer was lost: the
            // purchase key leads hosted_runtimes to the computer it bought.
            // Any other key is refused there (`HasComputer`).
            _ => self.computers.details(team_id, current).await?.size,
        };
        let name = AgentName::try_new(&record.persona_seed.name)?;
        let computer_id = self
            .computers
            .purchase(ComputerPurchase {
                purchase_key,
                team_id,
                created_by,
                agent: record.user_id.clone(),
                size,
                name,
            })
            .await?;
        tracing::Span::current().record("computer_id", tracing::field::display(computer_id));
        self.team_agent(record).await
    }

    #[tracing::instrument(name = "team_agents.list", skip_all, fields(team_id = %receipt.entity().entity_id), err)]
    async fn list(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<TeamAgents, TeamAgentError> {
        self.ensure_enabled(&acting_user(&receipt)?).await?;
        let records = self
            .repository
            .list_for_team(team_id(&receipt)?)
            .await
            .map_err(TeamAgentError::internal)?;
        let mut agents = Vec::with_capacity(records.len());
        for record in records {
            agents.push(self.team_agent(record).await?);
        }
        Ok(TeamAgents { agents })
    }

    #[tracing::instrument(
        name = "team_agents.delete",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref())),
        err
    )]
    async fn delete(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        // Not gated: an admin can always remove an agent, so its computer
        // stops billing even after the rollout is turned off.
        self.remove(receipt, agent).await
    }

    #[tracing::instrument(
        name = "team_agents.finish_removal",
        skip_all,
        fields(team_id = %team_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref()), seated),
        err
    )]
    async fn finish_removal(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        self.finish(team_id, agent).await
    }

    #[tracing::instrument(
        name = "team_agents.voice",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref())),
        err
    )]
    async fn voice(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<AgentVoice, TeamAgentError> {
        self.ensure_enabled(&acting_user(&receipt)?).await?;
        let record = self.team_record(&receipt, agent).await?;
        let model = self
            .repos
            .voice(&record.user_id, record.team_id)
            .await?
            .ok_or(TeamAgentError::NoVoice)?;
        Ok(AgentVoice { model })
    }

    #[tracing::instrument(
        name = "team_agents.set_voice",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref()), voice = %voice.model),
        err
    )]
    async fn set_voice(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        voice: AgentVoice,
    ) -> Result<AgentVoice, TeamAgentError> {
        self.ensure_enabled(&acting_user(&receipt)?).await?;
        let record = self.team_record(&receipt, agent).await?;
        self.repos
            .set_voice(&record.user_id, record.team_id, &voice.model)
            .await?;
        Ok(voice)
    }

    #[tracing::instrument(
        name = "team_agents.agent_online",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = tracing::field::Empty, computer_id = tracing::field::Empty, first = tracing::field::Empty),
        err
    )]
    async fn agent_online(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<(), TeamAgentError> {
        let agent = acting_user(&receipt)?;
        let team_id = team_id(&receipt)?;
        let span = tracing::Span::current();
        span.record(
            "agent_user_id",
            tracing::field::display(agent_credentials::telemetry_id(agent.as_ref())),
        );
        let record = self
            .repository
            .get(&agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|record| record.team_id == team_id)
            .ok_or(TeamAgentError::NotFound)?;
        let first = record.first_online_at.is_none();
        span.record("first", first);

        // Every report tells the computer, which is idempotent: a computer
        // whose agent was first stamped online before the computer recorded
        // its setup with it catches up on the agent's next report. Told
        // before the stamp, so a failed hand-off or notice is retried by the
        // agent's next report.
        let computer_id = self.computers.computer_for_agent(team_id, &agent).await?;
        if let Some(computer_id) = computer_id {
            span.record("computer_id", tracing::field::display(computer_id));
            self.computers.agent_online(team_id, computer_id).await?;
        }
        if !first {
            return Ok(());
        }
        if let (Some(computer_id), Some(inviter)) = (computer_id, record.created_by) {
            let computer = self.computers.details(team_id, computer_id).await?;
            self.notices
                .send(AgentReady {
                    computer_id,
                    team_id,
                    computer,
                    inviter,
                    agent: agent.clone(),
                    agent_name: record.persona_seed.name,
                })
                .await?;
        }
        self.repository
            .mark_online(&agent)
            .await
            .map_err(TeamAgentError::internal)
    }

    #[tracing::instrument(
        name = "team_agents.issue_enrollment",
        skip(self),
        fields(agent_user_id = tracing::field::Empty),
        err
    )]
    async fn issue_enrollment(
        &self,
        computer_id: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, AgentEnrollmentError> {
        let Some(agent) = self
            .computers
            .agent_of(computer_id)
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not read the computer's agent");
                AgentEnrollmentError::IssuanceFailed
            })?
        else {
            return Ok(None);
        };
        tracing::Span::current().record(
            "agent_user_id",
            tracing::field::display(agent_credentials::telemetry_id(agent.as_ref())),
        );
        let record = self
            .repository
            .get(&agent)
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not read the agent");
                AgentEnrollmentError::IssuanceFailed
            })?
            .ok_or(AgentEnrollmentError::NotFound)?;

        // A computer being removed may still redial before the seat goes,
        // and the agent is handed over before its purchase's charge settles,
        // so one released meanwhile (a declined charge) may too: no fresh key
        // or repository for it, or they would outlive the release.
        let state = self
            .computers
            .state(record.team_id, computer_id)
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not read the computer's state");
                AgentEnrollmentError::IssuanceFailed
            })?;
        if state == ComputerState::Released {
            tracing::info!("the computer is released; enrolling without its agent");
            return Ok(None);
        }

        // With the rollout off for the agent's creator (as its brain checks
        // it), the computer enrolls as a plain one: no fresh key or repo
        // token, no agent environment, so the agent doesn't start.
        if !agent_credentials::agent_teammates_enabled(&self.creators, self.flags.as_ref(), &agent)
            .await
        {
            tracing::warn!(
                "agent teammates are off for this agent (its creator's rollout); enrolling without it"
            );
            return Ok(None);
        }

        // Each guest creation gets fresh credentials; the previous ones stop
        // working, so a lost earlier guest can no longer act as the agent.
        let api_key = self.api_keys.mint(&agent).await.map_err(|error| {
            tracing::error!(error = ?error, "could not mint the agent's API key");
            AgentEnrollmentError::IssuanceFailed
        })?;
        let repo = self
            .repos
            .create(&agent, record.team_id, &record.persona_seed)
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not prepare the agent's repository");
                AgentEnrollmentError::IssuanceFailed
            })?;

        // A release while these were issued (a declined charge, or the agent
        // removed) may have revoked the agent's credentials before they
        // existed: revoke the key again and void the repo token by issuing
        // one nobody gets, as removing an agent does. The repository stays:
        // a removal keeps it, and a decline holds the agent with its repo
        // (`hold_declined`) until it is bought a computer again.
        if self.released(record.team_id, computer_id).await? {
            self.api_keys.revoke_all(&agent).await.map_err(|error| {
                tracing::error!(error = ?error, "could not revoke a released computer's agent key");
                AgentEnrollmentError::IssuanceFailed
            })?;
            self.repos
                .create(&agent, record.team_id, &record.persona_seed)
                .await
                .map_err(|error| {
                    tracing::error!(error = ?error, "could not void a released computer's repo token");
                    AgentEnrollmentError::IssuanceFailed
                })?;
            return Ok(None);
        }

        let mut values = BTreeMap::new();
        for (key, value) in self.environment.environment().map_err(|error| {
            tracing::error!(error = ?error, "could not resolve the agent's addresses");
            AgentEnrollmentError::IssuanceFailed
        })? {
            env_entry(&mut values, key, value)?;
        }
        env_entry(&mut values, env_keys::API_KEY, api_key.expose().to_owned())?;
        env_entry(
            &mut values,
            env_keys::ANTHROPIC_AUTH_TOKEN,
            api_key.expose().to_owned(),
        )?;
        env_entry(
            &mut values,
            env_keys::AGENT_USER_ID,
            agent.as_ref().to_owned(),
        )?;
        env_entry(
            &mut values,
            env_keys::AGENT_NAME,
            record.persona_seed.name.clone(),
        )?;
        env_entry(&mut values, env_keys::TEAM_ID, record.team_id.to_string())?;
        env_entry(&mut values, env_keys::COMPUTER_ID, computer_id.to_string())?;
        env_entry(&mut values, env_keys::REPO_URL, repo.url)?;
        env_entry(
            &mut values,
            env_keys::REPO_TOKEN,
            repo.token.expose().to_owned(),
        )?;
        let env = AgentEnv::new(values).map_err(|_| AgentEnrollmentError::IssuanceFailed)?;
        tracing::info!(generation = generation.get(), "issued agent enrollment");

        Ok(Some(AgentEnrollment {
            agent_user_id: agent,
            env,
        }))
    }
}

/// hosted_runtimes takes back the agent of a computer released after a failed
/// first start through here.
impl<
    Repository,
    Membership,
    ApiKeys,
    Repos,
    Computer,
    Creators,
    Flags,
    Notices,
    Mailboxes,
    Connections,
> hosted_runtimes::domain::ports::AgentInvites
    for TeamAgentServiceImpl<
        Repository,
        Membership,
        ApiKeys,
        Repos,
        Computer,
        Creators,
        Flags,
        Notices,
        Mailboxes,
        Connections,
    >
where
    Repository: TeamAgentRepository,
    Membership: TeamMembership,
    ApiKeys: AgentApiKeys,
    Repos: AgentRepos,
    Computer: Computers,
    Creators: agent_credentials::AgentCreators + 'static,
    Flags: FeatureFlags + 'static,
    Notices: AgentReadyNotices,
    Mailboxes: AgentMailboxes,
    Connections: AgentConnections,
{
    type Err = TeamAgentError;

    async fn undo_invite(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        TeamAgentServiceImpl::undo_invite(self, team_id, agent).await
    }

    async fn hold_declined(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        TeamAgentServiceImpl::hold_declined(self, team_id, agent).await
    }
}

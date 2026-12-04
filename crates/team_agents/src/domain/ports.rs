//! Ports for agent teammates.

use std::future::Future;

use entity_access::domain::models::{AdminTeamRole, EntityAccessReceipt, MemberTeamRole};
use hosted_runtimes::domain::{
    agent::{AgentEnrollment, AgentEnrollmentError},
    enrollment::EnrollmentGeneration,
};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::admission::AgentAccountFacts;
use super::browser_network::{BrowserCountry, ProxyCountry};
use super::models::{
    AgentApiKey, AgentReady, AgentRepo, ComputerDetails, ComputerId, ComputerPurchase,
    ComputerState, CreateTeamAgent, CreatedAccount, NewAgentAccount, PersonaSeed, TeamAgent,
    TeamAgentError, TeamAgentManager, TeamAgentProfileChange, TeamAgentRecord, TeamAgents,
    UpdateTeamAgent, VoiceModel,
};
use super::voice::AgentVoice;

/// Agent accounts and their `team_agents` rows.
pub trait TeamAgentRepository: Send + Sync + 'static {
    /// Storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Create the account (no sign-in, marked as an agent) and its
    /// `team_agents` row in one transaction. When the team already has an
    /// agent with the account's purchase key, creates nothing and returns
    /// that agent, including while another request is still creating it.
    fn create_account(
        &self,
        account: &NewAgentAccount,
    ) -> impl Future<Output = Result<CreatedAccount, Self::Err>> + Send;

    /// Delete the account; its `team_agents` row, membership and repo row
    /// cascade. Only to undo an invite that failed: a removed agent keeps
    /// its account, see [`Self::remove_seat`].
    fn delete_account(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Delete the agent's `team_agents` row, so nothing admits it as an
    /// agent any more, and mark its account deactivated (`"User"."deactivatedAt"`,
    /// which names lists show as `deactivated`). Its account and everything it
    /// owns stay; nothing references the row.
    fn remove_seat(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// One agent, if the account is one.
    fn get(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<TeamAgentRecord>, Self::Err>> + Send;

    /// A team's agents, oldest first.
    fn list_for_team(
        &self,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Vec<TeamAgentRecord>, Self::Err>> + Send;

    /// Apply an admin's edit to the `team_agents` row of `team_id`'s agent
    /// (its persona seed's name and job description) and to its account
    /// (`"User"` and `macro_user_info` names and picture), in one
    /// transaction. `false`, changing nothing, when the team has no such
    /// agent (one removed meanwhile).
    fn update_profile(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        change: &TeamAgentProfileChange,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Stamp the agent's first report of being online; a later report
    /// keeps the first time.
    fn mark_online(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Store the country the agent's browser exits in.
    fn set_browser_country(
        &self,
        user_id: &MacroUserIdStr<'_>,
        country: ProxyCountry,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Store the hash of the computer's browser network key
    /// ([`BrowserNetworkKey`](crate::domain::browser_network::key::BrowserNetworkKey)),
    /// replacing the last one, or clear it (`None`): the old key stops
    /// working either way.
    fn set_browser_network_key(
        &self,
        user_id: &MacroUserIdStr<'_>,
        key_hash: Option<crate::domain::browser_network::key::BrowserNetworkKeyHash>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// What an agent's own account says about it, for admission.
pub trait AgentAccounts: Send + Sync + 'static {
    /// Storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The account's facts, or none if it has no `team_agents` row.
    fn account_facts(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<AgentAccountFacts>, Self::Err>> + Send;
}

/// Who manages an agent teammate: the person who invited it, while they
/// are on its team. Services that let a teammate's owner change what it may
/// use (its connections) ask here.
pub trait TeamAgentManagers: Send + Sync + 'static {
    /// Storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Who manages `user`, if it is a teammate.
    fn manager(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<TeamAgentManager, Self::Err>> + Send;
}

/// Team membership through the teams domain.
pub trait TeamMembership: Send + Sync + 'static {
    /// Join the agent to the receipt's team with an included seat.
    fn add_agent(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// Take back [`Self::add_agent`] after a later step failed.
    fn undo_add_agent(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// Remove the agent from the team through the normal removal path.
    fn remove_agent(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// [`Self::remove_agent`] with no admin's receipt: taking back an agent
    /// whose computer was released after failing its first start, or an
    /// operator finishing a removal. `removed_by` is its inviter, or the
    /// agent itself when its seat is already gone. An agent no longer on the
    /// team is success.
    fn take_back_agent(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
        removed_by: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;
}

/// The agent's own Macro API key.
pub trait AgentApiKeys: Send + Sync + 'static {
    /// Revoke every key the agent has; it can't call Macro afterwards.
    fn revoke_all(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// Mint a new key, replacing the agent's previous one.
    fn mint(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<AgentApiKey, TeamAgentError>> + Send;

    /// Mint a new key beside the agent's current ones, which keep working
    /// until the agent presents the new one ([`Self::retire_superseded`]),
    /// so an environment that never reaches the agent locks nothing out.
    fn mint_alongside(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<AgentApiKey, TeamAgentError>> + Send;

    /// The agent presented `key`: revoke its keys minted before it, which
    /// `key` replaced. A key the agent doesn't hold revokes nothing. How
    /// many were revoked.
    fn retire_superseded(
        &self,
        agent: &MacroUserIdStr<'_>,
        key: &AgentApiKey,
    ) -> impl Future<Output = Result<u64, TeamAgentError>> + Send;
}

/// The agent's own email mailbox, hosted by email_service.
pub trait AgentMailboxes: Send + Sync + 'static {
    /// Make the agent's mailbox now. A failure is recorded and retried in
    /// the background by the mailbox's owner; the caller only logs it.
    fn provision(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// Delete the agent's mailbox and its mail; an agent without one is
    /// success, and so is a repeat.
    fn release(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;
}

/// The apps and servers the agent is connected to, held under its own
/// account.
pub trait AgentConnections: Send + Sync + 'static {
    /// Remove every connection the agent holds, revoking each upstream where
    /// its provider can. An agent holding none is success, and so is a
    /// repeat; one that would not go fails the call, and a repeat finishes.
    fn revoke_all(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;
}

/// The agent's workspace repository.
pub trait AgentRepos: Send + Sync + 'static {
    /// Create the repository from the seed, or keep an existing one, and
    /// issue a new token; the previous token stops working.
    fn create(
        &self,
        agent: &MacroUserIdStr<'_>,
        team_id: Uuid,
        seed: &PersonaSeed,
    ) -> impl Future<Output = Result<AgentRepo, TeamAgentError>> + Send;

    /// Create the repository from the seed if it is missing, issuing no
    /// token and leaving an existing one's token alone, so it never races
    /// [`Self::create`] at enrollment for the live token.
    fn seed(
        &self,
        agent: &MacroUserIdStr<'_>,
        team_id: Uuid,
        seed: &PersonaSeed,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// Delete the repository; a missing one is success.
    fn delete(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// The voice committed in the agent's repository, if it has a valid one.
    fn voice(
        &self,
        agent: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Option<VoiceModel>, TeamAgentError>> + Send;

    /// Commit a voice to the agent's repository as Macro.
    fn set_voice(
        &self,
        agent: &MacroUserIdStr<'_>,
        team_id: Uuid,
        voice: &VoiceModel,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// Commit an admin's rename or job description change to the agent's
    /// repository as Macro, keeping everything else the agent wrote there.
    /// An agent with no repository yet is success: its repository is created
    /// from the persona seed, which already carries the change.
    fn set_profile(
        &self,
        agent: &MacroUserIdStr<'_>,
        team_id: Uuid,
        name: Option<&str>,
        job_description: Option<&str>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;
}

/// Telling other people's clients that an agent's picture changed, as a
/// person's own picture change does. Fire and forget: the picture is already
/// saved, so a failure is logged, never returned.
pub trait AgentPictureEvents: Send + Sync + 'static {
    /// The agent's picture is now `url`, or was removed.
    fn picture_changed(&self, agent: &MacroUserIdStr<'_>, url: Option<&str>);
}

/// The agent's Macro computer, through hosted_runtimes.
pub trait Computers: Send + Sync + 'static {
    /// Buy a computer for the agent through the normal purchase path.
    fn purchase(
        &self,
        purchase: ComputerPurchase,
    ) -> impl Future<Output = Result<ComputerId, TeamAgentError>> + Send;

    /// The team's computer bought for this agent, if any.
    fn computer_for_agent(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ComputerId>, TeamAgentError>> + Send;

    /// The agent a computer runs, if any.
    fn agent_of(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>, TeamAgentError>> + Send;

    /// Where the computer is.
    fn state(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<ComputerState, TeamAgentError>> + Send;

    /// The computer's name and harness, for the agent's ready notice.
    fn details(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<ComputerDetails, TeamAgentError>> + Send;

    /// Refuse `buyer` when the computers rollout doesn't include them, before
    /// anything is created for the purchase.
    fn require_purchase_rollout(
        &self,
        buyer: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// Release the computer now; an already released one is success.
    fn release(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// The agent the computer runs reported itself online, which ends the
    /// computer's first start. Telling it again changes nothing.
    fn agent_online(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;
}

/// Telling an agent's inviter that the agent is up.
pub trait AgentReadyNotices: Send + Sync + 'static {
    /// Deliver `notice`. Delivering it again must not notify twice.
    fn send(&self, notice: AgentReady) -> impl Future<Output = Result<(), TeamAgentError>> + Send;
}

/// The computer-facing addresses an agent's brain uses, resolved per
/// enrollment.
pub trait EnrollmentEnvironment: Send + Sync + 'static {
    /// Variable name and value pairs, all single lines.
    fn environment(&self) -> Result<Vec<(&'static str, String)>, TeamAgentError>;
}

/// Agent teammates.
pub trait TeamAgentService: Send + Sync + 'static {
    /// Invite an agent teammate: its account, team membership, workspace
    /// repository and computer. Undoes everything before the purchase if a
    /// step fails.
    fn create(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        request: CreateTeamAgent,
    ) -> impl Future<Output = Result<TeamAgent, TeamAgentError>> + Send;

    /// The receipt team's agents.
    fn list(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<TeamAgents, TeamAgentError>> + Send;

    /// Remove an agent: release its computer, revoke its keys and its
    /// connections, delete its mailbox and its repository, take it off the
    /// team and delete its seat, last. Its account and what it shared stay
    /// (deactivated). Every step is idempotent; a failed one but the
    /// mailbox (best effort) fails the removal with the agent still listed,
    /// so removing it again finishes.
    /// Not gated by the rollout, so an admin can always take an agent back.
    fn delete(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// Finish removing an agent from `team_id` as [`Self::delete`] does, for
    /// operators, with or without its seat: one a removal left half done
    /// (its seat gone, its membership or repository left) is finished. Not
    /// found for an account that isn't an agent's or is seated on another
    /// team. Safe to repeat.
    fn finish_removal(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// The voice an agent on the receipt's team speaks with on calls.
    fn voice(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<AgentVoice, TeamAgentError>> + Send;

    /// Change the voice of an agent on the receipt's team; it applies from
    /// the agent's next call.
    fn set_voice(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        voice: AgentVoice,
    ) -> impl Future<Output = Result<AgentVoice, TeamAgentError>> + Send;

    /// Change the name, picture or job description of an agent on the
    /// receipt's team, where every client and the agent itself see them, and
    /// answer with the agent as the list shows it. Safe to repeat.
    fn update(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        request: UpdateTeamAgent,
    ) -> impl Future<Output = Result<TeamAgent, TeamAgentError>> + Send;

    /// The calling agent changes its own name, picture or job description,
    /// as [`Self::update`] does for an admin, and gets itself back as the
    /// list shows it. Only its own record: refused (not found) for an
    /// account that isn't an agent of the receipt's team. Safe to repeat.
    fn update_own(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
        request: UpdateTeamAgent,
    ) -> impl Future<Output = Result<TeamAgent, TeamAgentError>> + Send;

    /// The calling agent reports that it is online. The first report makes
    /// it `running` and tells its inviter it is ready; later ones change
    /// nothing. The API key it reported with, if any, retires the agent's
    /// keys minted before it (a redelivered environment's predecessors).
    /// Refused for an account that isn't an agent of the receipt's team.
    fn agent_online(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
        presented_key: Option<AgentApiKey>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// The country the browser of an agent on the receipt's team exits in.
    fn browser_country(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<BrowserCountry, TeamAgentError>> + Send;

    /// Change the country the browser of an agent on the receipt's team
    /// exits in; its computer reads it again when its agent environment
    /// changes, it boots, or its browser is restarted on purpose.
    fn set_browser_country(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        country: BrowserCountry,
    ) -> impl Future<Output = Result<BrowserCountry, TeamAgentError>> + Send;

    /// The agent part of a computer's enrollment: fresh credentials and its
    /// environment, or `None` when the computer runs no agent.
    fn issue_enrollment(
        &self,
        computer_id: ComputerId,
        generation: EnrollmentGeneration,
    ) -> impl Future<Output = Result<Option<AgentEnrollment>, AgentEnrollmentError>> + Send;

    /// [`Self::issue_enrollment`] again for the computer's running guest
    /// (the same `generation`), to hand the agent a changed environment: the
    /// agent's current API key keeps working until the agent reports online
    /// with the new one. Its repository token and the computer's browser
    /// network key are single and replaced at once, as at a new guest.
    fn redeliver_enrollment(
        &self,
        computer_id: ComputerId,
        generation: EnrollmentGeneration,
    ) -> impl Future<Output = Result<Option<AgentEnrollment>, AgentEnrollmentError>> + Send;
}

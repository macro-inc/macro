//! Ports (trait contracts) for the account manager domain.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::models::{
    AccountManagerActor, AccountManagerDecision, AccountManagerError, AccountManagerGrant,
    AccountManagerGrantEvent, AccountManagerNotice, AccountManagerProfile,
    AccountManagerRequestRecord, AccountManagerRole, ActorCredential, AgentAccountManagement,
    CallerSignIn, HistoryCursor, HistoryPage, RequestLoad, ScopeSet, SetAccountManagement,
    SettingAccess, SingleAccountRule, TeamAccountManagers, TeamAdmin,
};

/// Outbound persistence port for grants. Every status change is one conditional
/// write, returning `None` when the grant isn't in the required state.
pub trait AccountManagerRepo: Send + Sync + 'static {
    /// The error type returned by repository operations.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Whether the user is an agent account. `None` when there is no such user.
    fn is_agent(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<bool>, Self::Err>> + Send;

    /// Count the requests around a new one from `requester` to `target`:
    /// those `requester` made since `since`, and those pending on `target`'s
    /// answer at `now`.
    fn request_load(
        &self,
        requester: &MacroUserIdStr<'_>,
        target: &MacroUserIdStr<'_>,
        since: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<RequestLoad, Self::Err>> + Send;

    /// Whether `manager` is an agent teammate on a team `managed` belongs to,
    /// with both still members.
    fn share_team(
        &self,
        manager: &MacroUserIdStr<'_>,
        managed: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Who an agent teammate is: its team and creator. `None` when
    /// the account isn't an agent teammate.
    fn manager_profile(
        &self,
        manager: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<AccountManagerProfile>, Self::Err>> + Send;

    /// Open a request for `scopes`, or return the pair's request that is
    /// already pending. When the pending request was made by the same side
    /// and `rescope` is set, its scopes become `scopes` in place. Records
    /// `requested` for a new request, and `expired` for the pair's lapsed
    /// request it clears out of the way, in the same transaction.
    #[expect(
        clippy::too_many_arguments,
        reason = "one conditional write: the pair, who asks, what for, and until when"
    )]
    fn open_request(
        &self,
        id: Uuid,
        managed: &MacroUserIdStr<'_>,
        manager: &MacroUserIdStr<'_>,
        requested_by: AccountManagerRole,
        scopes: ScopeSet,
        rescope: bool,
        expires_at: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> impl Future<Output = Result<OpenedRequest, Self::Err>> + Send;

    /// Load one grant.
    fn get(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<AccountManagerGrant>, Self::Err>> + Send;

    /// List the grants on an account that are approved or active.
    fn list_for_managed(
        &self,
        managed: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<AccountManagerGrant>, Self::Err>> + Send;

    /// The newest grant between two accounts, whichever side manages, in any
    /// status.
    fn latest_between(
        &self,
        user: &MacroUserIdStr<'_>,
        counterparty: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<AccountManagerGrant>, Self::Err>> + Send;

    /// Resolve an unexpired pending request, recording `approved` or
    /// `declined`. Approving stores `scopes` and activates it at `now` until
    /// `access_expires_at`, revoking (as `replaced`) the pair's earlier active
    /// grant in the same transaction; declining ends it.
    fn respond(
        &self,
        id: Uuid,
        decision: AccountManagerDecision,
        scopes: ScopeSet,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> impl Future<Output = Result<Option<AccountManagerGrant>, Self::Err>> + Send;

    /// Activate a legacy, unexpired `approved` grant at `now` until
    /// `access_expires_at`, without a key, revoking (as `replaced`) the pair's
    /// earlier active grant in the same transaction. Records `claimed`.
    fn accept(
        &self,
        id: Uuid,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> impl Future<Output = Result<Option<AccountManagerGrant>, Self::Err>> + Send;

    /// Extend active access, lapsed or not, to `access_expires_at` and
    /// restart its idle clock at `now`, recording `renewed`.
    fn renew(
        &self,
        id: Uuid,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> impl Future<Output = Result<Option<AccountManagerGrant>, Self::Err>> + Send;

    /// Replace the scopes of an active grant, or of an approved one that
    /// hasn't expired.
    fn set_scopes(
        &self,
        id: Uuid,
        scopes: ScopeSet,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<AccountManagerGrant>, Self::Err>> + Send;

    /// End a pending, approved, or active grant, invalidating its credential,
    /// and record `revoked`.
    fn revoke(
        &self,
        id: Uuid,
        actor: Option<&AccountManagerActor<'_>>,
    ) -> impl Future<Output = Result<Option<AccountManagerGrant>, Self::Err>> + Send;

    /// The history of every grant on `managed`'s account, newest first,
    /// strictly before `before`. Outlives the grants and the manager account.
    fn list_events_for_managed(
        &self,
        managed: &MacroUserIdStr<'_>,
        before: Option<HistoryCursor>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<(HistoryCursor, AccountManagerGrantEvent)>, Self::Err>> + Send;

    /// Whether `grant_id` was ever a grant on `managed`'s account, from its
    /// history.
    fn is_managed_grant(
        &self,
        managed: &MacroUserIdStr<'_>,
        grant_id: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// The requests a grant's credential made, newest first, strictly before
    /// `before`.
    fn list_requests(
        &self,
        grant_id: Uuid,
        before: Option<HistoryCursor>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<(HistoryCursor, AccountManagerRequestRecord)>, Self::Err>> + Send;

    /// Whether `managed` may be managed: `false` when their team turned
    /// account managers off; `true` without a team.
    fn team_allows(
        &self,
        managed: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Whether the team allows account managers, and the approved and active
    /// grants on its members' accounts. `None` when there is no such team.
    fn team_account_managers(
        &self,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Option<TeamAccountManagers>, Self::Err>> + Send;

    /// Turn account managers on or off for a team. Turning them off revokes
    /// every pending, approved and active grant on a member's account in the
    /// same transaction, recording `revoked` with `actor`. Returns the revoked
    /// grants' ids, or `None` when there is no such team.
    fn set_team_enabled(
        &self,
        team_id: Uuid,
        enabled: bool,
        actor: &AccountManagerActor<'_>,
    ) -> impl Future<Output = Result<Option<Vec<Uuid>>, Self::Err>> + Send;

    /// Up to `limit` approvals, claims and first uses whose managed person
    /// hasn't been told yet, oldest first.
    fn unnotified(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<AccountManagerNotice>, Self::Err>> + Send;

    /// Record that the managed person was told about an event.
    fn mark_notified(&self, event_id: i64) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Whether an agent teammate has multiple account management on. `None`
    /// when the account isn't an agent teammate.
    fn multiple_account_management(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<bool>, Self::Err>> + Send;

    /// Whether `manager` has an open grant (active, lapsed or not, or pending
    /// or approved and unexpired at `now`) on an account other than `managed`.
    fn manages_another(
        &self,
        manager: &MacroUserIdStr<'_>,
        managed: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// An agent teammate's setting and what it uses now. `None` when the
    /// account isn't an agent teammate.
    fn account_management(
        &self,
        agent: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<AgentAccountManagement>, Self::Err>> + Send;

    /// What `caller` may do with `agent`'s setting.
    fn setting_access(
        &self,
        caller: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<SettingAccess, Self::Err>> + Send;

    /// Turn an agent's multiple account management on or off under its row
    /// lock, recording the change (when it is one) with `actor`. Turning it
    /// off while the agent manages more than one account or is managed changes
    /// nothing and answers [`SetAccountManagement::InUse`].
    fn set_multiple_account_management(
        &self,
        agent: &MacroUserIdStr<'_>,
        enabled: bool,
        now: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> impl Future<Output = Result<SetAccountManagement, Self::Err>> + Send;

    /// The single-account rule a failed write broke, when the storage refused
    /// it for that (a concurrent change won the race).
    fn broken_rule(error: &Self::Err) -> Option<SingleAccountRule>;
}

/// Outbound port that tells the managed person (in-app and by email) that an
/// agent was approved to manage their account, claimed it, or first used it.
pub trait AccountManagerNotifier: Send + Sync + 'static {
    /// Send one notice. Sending the same notice again must not notify twice.
    fn notify(
        &self,
        notice: &AccountManagerNotice,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// The result of opening a request.
#[derive(Debug, Clone)]
pub struct OpenedRequest {
    /// The pending request.
    pub grant: AccountManagerGrant,
    /// `false` when the pair already had this request pending.
    pub created: bool,
}

/// Outbound port that tells the other side, in the pair's DM.
pub trait AccountManagerDelivery: Send + Sync + 'static {
    /// Post the request card as `sender`.
    fn deliver_request(
        &self,
        sender: &MacroUserIdStr<'static>,
        recipient: &MacroUserIdStr<'static>,
        grant_id: Uuid,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;

    /// Post the one-time link as `sender`, the side that approved.
    fn deliver_approval(
        &self,
        sender: &MacroUserIdStr<'static>,
        recipient: &MacroUserIdStr<'static>,
        grant_id: Uuid,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// Inbound service port: the account manager API used by drivers (HTTP).
pub trait AccountManagerService: Send + Sync + 'static {
    /// Ask `counterparty` for a grant in which the caller takes `caller_role`,
    /// reaching `scopes` ([`ScopeSet::DEFAULT_REQUEST`] when `None`). Asking
    /// again while the caller's request is pending changes its scopes. A
    /// person asks only from a [`CallerSignIn::PersonalSession`].
    fn request(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        counterparty: &MacroUserIdStr<'static>,
        caller_role: AccountManagerRole,
        scopes: Option<ScopeSet>,
        sign_in: CallerSignIn,
    ) -> impl Future<Output = Result<AccountManagerGrant, AccountManagerError>> + Send;

    /// Read a grant the caller is part of.
    fn get(
        &self,
        caller: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> impl Future<Output = Result<AccountManagerGrant, AccountManagerError>> + Send;

    /// List the managers of the caller's account.
    fn list_managers(
        &self,
        caller: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<AccountManagerGrant>, AccountManagerError>> + Send;

    /// The newest grant between the caller and `counterparty`, in either
    /// direction and any status, or `None` when they have never had one.
    fn get_pair(
        &self,
        caller: &MacroUserIdStr<'static>,
        counterparty: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<AccountManagerGrant>, AccountManagerError>> + Send;

    /// Approve or decline a request the caller didn't make. The managed side
    /// may approve other `scopes` than requested; the manager approves the
    /// requested ones, so `scopes` must be `None` or equal to them. A person
    /// approves only from a [`CallerSignIn::PersonalSession`]. Approval
    /// activates the grant: the manager then acts by delegation, with its own
    /// API key and the grant id.
    fn respond(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        id: Uuid,
        decision: AccountManagerDecision,
        scopes: Option<ScopeSet>,
        sign_in: CallerSignIn,
    ) -> impl Future<Output = Result<AccountManagerGrant, AccountManagerError>> + Send;

    /// The manager accepts a legacy `approved` grant (approved before
    /// approval activated grants), activating it without a key.
    fn accept(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        id: Uuid,
    ) -> impl Future<Output = Result<AccountManagerGrant, AccountManagerError>> + Send;

    /// Change what an approved or active grant reaches. Only the managed
    /// side may, narrowing or widening, from a [`CallerSignIn::PersonalSession`];
    /// an agent that needs more asks again.
    fn set_scopes(
        &self,
        caller: &MacroUserIdStr<'static>,
        id: Uuid,
        scopes: ScopeSet,
        sign_in: CallerSignIn,
    ) -> impl Future<Output = Result<AccountManagerGrant, AccountManagerError>> + Send;

    /// Extend the caller's access by a manager for another
    /// [`crate::models::ACCESS_WINDOW`], restoring it if it lapsed. Only the
    /// managed account renews, from a [`CallerSignIn::PersonalSession`].
    fn renew(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        id: Uuid,
        sign_in: CallerSignIn,
    ) -> impl Future<Output = Result<AccountManagerGrant, AccountManagerError>> + Send;

    /// End a grant: either side may withdraw it at any point.
    fn revoke(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        id: Uuid,
    ) -> impl Future<Output = Result<AccountManagerGrant, AccountManagerError>> + Send;

    /// The history of every grant on the caller's account, newest first,
    /// including ended grants and deleted managers.
    fn history(
        &self,
        caller: &MacroUserIdStr<'static>,
        before: Option<HistoryCursor>,
        limit: u32,
    ) -> impl Future<Output = Result<HistoryPage<AccountManagerGrantEvent>, AccountManagerError>> + Send;

    /// The requests one grant on the caller's account made, newest first.
    fn grant_activity(
        &self,
        caller: &MacroUserIdStr<'static>,
        grant_id: Uuid,
        before: Option<HistoryCursor>,
        limit: u32,
    ) -> impl Future<Output = Result<HistoryPage<AccountManagerRequestRecord>, AccountManagerError>> + Send;

    /// Who manages accounts on the admin's team, and whether it allows it.
    fn team_account_managers(
        &self,
        admin: TeamAdmin,
    ) -> impl Future<Output = Result<TeamAccountManagers, AccountManagerError>> + Send;

    /// An agent teammate's account management setting. Its owner, an admin
    /// of its team, and the agent itself may read it.
    fn account_management(
        &self,
        caller: &MacroUserIdStr<'static>,
        agent: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<AgentAccountManagement, AccountManagerError>> + Send;

    /// Turn an agent teammate's multiple account management on or off. Only
    /// its owner or an admin of its team may; turning it off is refused while
    /// the agent manages more than one account or its own account is managed.
    fn set_multiple_account_management(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        agent: &MacroUserIdStr<'static>,
        enabled: bool,
    ) -> impl Future<Output = Result<AgentAccountManagement, AccountManagerError>> + Send;

    /// Turn account managers on or off for the admin's team; off revokes every
    /// grant on its members' accounts.
    fn set_team_enabled(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        admin: TeamAdmin,
        enabled: bool,
    ) -> impl Future<Output = Result<TeamAccountManagers, AccountManagerError>> + Send;
}

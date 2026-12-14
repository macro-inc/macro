//! Account manager service implementation.

#[cfg(test)]
mod test;

use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::models::{
    ACCESS_WINDOW, AGENT_NOT_MANAGEABLE, AccountManagerActor, AccountManagerDecision,
    AccountManagerError, AccountManagerGrant, AccountManagerGrantEvent, AccountManagerGrantStatus,
    AccountManagerRequestRecord, AccountManagerRole, ActorCredential, AgentAccountManagement,
    CallerSignIn, HistoryCursor, HistoryPage, MAX_HISTORY_PAGE, NOT_CONFIGURER, NOTICE_BATCH,
    REQUEST_WINDOW, RESPONSE_WINDOW, SINGLE_ACCOUNT_MANAGED, SINGLE_ACCOUNT_MANAGER, ScopeSet,
    SetAccountManagement, SettingAccess, SingleAccountRule, TEAM_DISABLED, TeamAccountManagers,
    TeamAdmin,
};
use crate::ports::{
    AccountManagerDelivery, AccountManagerNotifier, AccountManagerRepo, AccountManagerService,
};

/// One page from rows fetched with one more than the page holds.
fn page<T>(mut rows: Vec<(HistoryCursor, T)>, limit: u32) -> HistoryPage<T> {
    let limit = limit as usize;
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next_cursor = more
        .then(|| rows.last().map(|(cursor, _)| *cursor))
        .flatten();
    HistoryPage {
        items: rows.into_iter().map(|(_, item)| item).collect(),
        next_cursor,
    }
}

/// A requested page size, held to `1..=MAX_HISTORY_PAGE`.
fn page_size(limit: u32) -> u32 {
    limit.clamp(1, MAX_HISTORY_PAGE)
}
/// Refusal for a person's side of a grant made without their own session.
pub const NEEDS_SESSION: &str = "A person asks for, approves or rescopes an account manager only from the Macro app, signed in. An API key, an API token or a program can't.";

/// Refusal for a pair that doesn't share a team.
pub const NOT_TEAMMATES: &str =
    "An account manager must be an agent teammate on a team the person belongs to.";

/// Refusal when the database stopped turning the setting off: a grant opened
/// meanwhile.
pub const MULTIPLE_IN_USE: &str = "Multiple account management is in use: the agent manages more than one account or its own account is managed. Revoke those grants first, then turn it off.";

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> AccountManagerError {
    rootcause::Report::new(error).into_dynamic().into()
}

/// Concrete account manager service.
#[derive(Debug, Clone)]
pub struct AccountManagerServiceImpl<R, D, N> {
    repo: R,
    delivery: D,
    notifier: N,
}

impl<R, D, N> AccountManagerServiceImpl<R, D, N>
where
    R: AccountManagerRepo,
    D: AccountManagerDelivery,
    N: AccountManagerNotifier,
{
    /// Create the service from its repository, DM delivery and the notices
    /// sent to the managed person.
    pub fn new(repo: R, delivery: D, notifier: N) -> Self {
        Self {
            repo,
            delivery,
            notifier,
        }
    }

    /// A repository error, as the single-account rule it broke when the
    /// database refused a write for one (a concurrent change won the race).
    fn repo_error(error: R::Err) -> AccountManagerError {
        match R::broken_rule(&error) {
            Some(SingleAccountRule::ManagerHasAnotherAccount) => {
                tracing::warn!(
                    "the database refused a second account for a single-account manager"
                );
                AccountManagerError::Conflict(SINGLE_ACCOUNT_MANAGER)
            }
            Some(SingleAccountRule::ManagedAgentIsSingle) => {
                AccountManagerError::Forbidden(SINGLE_ACCOUNT_MANAGED)
            }
            Some(SingleAccountRule::MultipleInUse) => {
                AccountManagerError::Conflict(MULTIPLE_IN_USE)
            }
            None => internal(error),
        }
    }

    /// Refuse a grant of `managed` to `manager` that would break a
    /// single-account rule: a single-account manager manages one account,
    /// and an agent's own account is managed only when it has multiple
    /// account management on. The database holds both rules too, against
    /// races; this says why first.
    async fn require_single_account_rules(
        &self,
        managed: &MacroUserIdStr<'_>,
        manager: &MacroUserIdStr<'_>,
        managed_is_agent: bool,
    ) -> Result<(), AccountManagerError> {
        if managed_is_agent {
            match self
                .repo
                .multiple_account_management(managed)
                .await
                .map_err(internal)?
            {
                Some(true) => {}
                Some(false) => return Err(AccountManagerError::Forbidden(SINGLE_ACCOUNT_MANAGED)),
                None => return Err(AccountManagerError::Forbidden(AGENT_NOT_MANAGEABLE)),
            }
        }

        let multiple = self
            .repo
            .multiple_account_management(manager)
            .await
            .map_err(internal)?
            .unwrap_or(false);
        if !multiple
            && self
                .repo
                .manages_another(manager, managed, Utc::now())
                .await
                .map_err(internal)?
        {
            return Err(AccountManagerError::Conflict(SINGLE_ACCOUNT_MANAGER));
        }
        Ok(())
    }

    /// Whether the managed account is an agent; `false` for a person or an
    /// account that no longer exists.
    async fn is_agent(&self, user: &MacroUserIdStr<'_>) -> Result<bool, AccountManagerError> {
        Ok(self.repo.is_agent(user).await.map_err(internal)? == Some(true))
    }

    /// The managed side's own decision: a person makes it in their own
    /// signed-in session; an agent teammate whose owner turned on multiple
    /// account management makes it with its own API key (the routes refuse
    /// its programs).
    fn require_managed_consent(
        managed_is_agent: bool,
        sign_in: CallerSignIn,
    ) -> Result<(), AccountManagerError> {
        if managed_is_agent || sign_in == CallerSignIn::PersonalSession {
            Ok(())
        } else {
            Err(AccountManagerError::Forbidden(NEEDS_SESSION))
        }
    }

    /// Refuse when the managed person's team turned account managers off.
    async fn require_team_allows(
        &self,
        managed: &MacroUserIdStr<'_>,
    ) -> Result<(), AccountManagerError> {
        if self.repo.team_allows(managed).await.map_err(internal)? {
            Ok(())
        } else {
            Err(AccountManagerError::Forbidden(TEAM_DISABLED))
        }
    }

    /// Tell managed people about approvals, claims and first uses they
    /// haven't heard about, once each. A notice that fails stays queued for
    /// the next pass. Returns how many were sent.
    #[tracing::instrument(
        name = "account_manager.send_notices",
        err,
        skip_all,
        fields(sent = tracing::field::Empty, failed = tracing::field::Empty)
    )]
    pub async fn send_notices(&self) -> Result<usize, AccountManagerError> {
        let mut sent = 0;
        let mut failed = 0;
        for notice in self.repo.unnotified(NOTICE_BATCH).await.map_err(internal)? {
            match self.notifier.notify(&notice).await {
                Ok(()) => {
                    self.repo
                        .mark_notified(notice.event_id)
                        .await
                        .map_err(internal)?;
                    sent += 1;
                }
                Err(error) => {
                    failed += 1;
                    tracing::warn!(
                        error = ?error,
                        grant_id = %notice.grant_id,
                        event_id = notice.event_id,
                        "could not send an account manager notice; retained for retry"
                    );
                }
            }
        }
        let span = tracing::Span::current();
        span.record("sent", sent);
        span.record("failed", failed);
        Ok(sent)
    }

    /// Load a grant the caller is part of. A stranger gets the same answer as
    /// for a grant that doesn't exist.
    async fn load(
        &self,
        caller: &MacroUserIdStr<'_>,
        id: Uuid,
    ) -> Result<(AccountManagerGrant, AccountManagerRole), AccountManagerError> {
        let grant = self
            .repo
            .get(id)
            .await
            .map_err(internal)?
            .ok_or(AccountManagerError::NotFound)?;
        let role = grant.role_of(caller).ok_or(AccountManagerError::NotFound)?;

        Ok((grant.at(Utc::now()), role))
    }

    /// End an open grant whose agent and person no longer share a team, so
    /// every read shows what the credential can do. Returns the grant as it
    /// now stands, and whether this call ended it.
    async fn settle(
        &self,
        grant: AccountManagerGrant,
    ) -> Result<(AccountManagerGrant, bool), AccountManagerError> {
        let open = matches!(
            grant.status,
            AccountManagerGrantStatus::Pending
                | AccountManagerGrantStatus::Approved
                | AccountManagerGrantStatus::Active
        );
        if !open
            || self
                .repo
                .share_team(&grant.manager_user_id, &grant.managed_user_id)
                .await
                .map_err(internal)?
        {
            return Ok((grant, false));
        }

        tracing::info!(
            grant_id = %grant.id,
            "ended an account manager grant: the agent and the person no longer share a team"
        );
        // No one made this change: it is recorded as the system's.
        match self.repo.revoke(grant.id, None).await.map_err(internal)? {
            Some(revoked) => Ok((revoked, true)),
            // Something else moved it first; show where it went.
            None => {
                let current = self.repo.get(grant.id).await.map_err(internal)?;
                Ok((current.unwrap_or(grant).at(Utc::now()), false))
            }
        }
    }

    /// Attach who the manager is, for a person deciding about it.
    async fn with_profile(
        &self,
        mut grant: AccountManagerGrant,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        grant.manager_profile = self
            .repo
            .manager_profile(&grant.manager_user_id)
            .await
            .map_err(internal)?;
        Ok(grant)
    }
}

/// A grant reaches something: an empty set is refused.
fn non_empty(scopes: ScopeSet) -> Result<ScopeSet, AccountManagerError> {
    if scopes.is_empty() {
        return Err(AccountManagerError::BadRequest(
            "a grant needs at least one scope",
        ));
    }
    Ok(scopes)
}

impl<R, D, N> AccountManagerService for AccountManagerServiceImpl<R, D, N>
where
    R: AccountManagerRepo,
    D: AccountManagerDelivery,
    N: AccountManagerNotifier,
{
    #[tracing::instrument(
        err,
        skip_all,
        fields(
            role = %caller_role,
            credential = %credential,
            scopes = ?scopes,
            grant_id = tracing::field::Empty
        )
    )]
    async fn request(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        counterparty: &MacroUserIdStr<'static>,
        caller_role: AccountManagerRole,
        scopes: Option<ScopeSet>,
        sign_in: CallerSignIn,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        let rescope = scopes.is_some();
        let scopes = non_empty(scopes.unwrap_or(ScopeSet::DEFAULT_REQUEST))?;

        if caller.as_ref() == counterparty.as_ref() {
            return Err(AccountManagerError::BadRequest(
                "an account cannot manage itself",
            ));
        }

        let (managed, manager) = match caller_role {
            AccountManagerRole::Managed => (caller, counterparty),
            AccountManagerRole::Manager => (counterparty, caller),
        };

        let manager_is_agent = self.repo.is_agent(manager).await.map_err(internal)?;
        let managed_is_agent = self.repo.is_agent(managed).await.map_err(internal)?;
        if manager_is_agent.is_none() || managed_is_agent.is_none() {
            return Err(AccountManagerError::BadRequest("no such user"));
        }
        if manager_is_agent != Some(true) {
            return Err(AccountManagerError::BadRequest(
                "only an agent account can be an account manager",
            ));
        }

        let managed_is_agent = managed_is_agent == Some(true);
        // Asking to be managed hands over the account once the agent accepts,
        // so it is the managed side's own decision.
        if caller_role == AccountManagerRole::Managed {
            Self::require_managed_consent(managed_is_agent, sign_in)?;
        }
        self.require_team_allows(managed).await?;

        // Anyone can sign up an agent account and pick its display name, so
        // only an agent the person's team runs may ask or be asked.
        if !self
            .repo
            .share_team(manager, managed)
            .await
            .map_err(internal)?
        {
            return Err(AccountManagerError::Forbidden(NOT_TEAMMATES));
        }

        // An agent acts on what it reads, so a message could talk it into
        // approving a request and giving up its whole account: only an agent
        // its owner opted in can be managed.
        self.require_single_account_rules(managed, manager, managed_is_agent)
            .await?;

        let now = Utc::now();
        let load = self
            .repo
            .request_load(caller, counterparty, now - REQUEST_WINDOW, now)
            .await
            .map_err(internal)?;
        if let Some(refusal) = load.refusal() {
            tracing::warn!(
                recent_by_requester = load.recent_by_requester,
                pending_for_target = load.pending_for_target,
                "refused an account manager request over its rate limit"
            );
            return Err(AccountManagerError::RateLimited(refusal));
        }

        let expires_at = now + RESPONSE_WINDOW;
        let actor = AccountManagerActor {
            user_id: caller,
            credential,
        };
        let opened = self
            .repo
            .open_request(
                Uuid::now_v7(),
                managed,
                manager,
                caller_role,
                scopes,
                rescope,
                expires_at,
                &actor,
            )
            .await
            .map_err(Self::repo_error)?;
        tracing::Span::current().record("grant_id", tracing::field::display(opened.grant.id));

        if !opened.created {
            return Ok(opened.grant);
        }

        // A request the other side never hears about must not block a retry.
        if let Err(error) = self
            .delivery
            .deliver_request(caller, counterparty, opened.grant.id)
            .await
        {
            self.repo
                .revoke(opened.grant.id, Some(&actor))
                .await
                .map_err(internal)?;
            return Err(error.into());
        }

        Ok(opened.grant)
    }

    #[tracing::instrument(err, skip(self, caller))]
    async fn get(
        &self,
        caller: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        let (grant, _) = self.load(caller, id).await?;
        let (grant, _) = self.settle(grant).await?;
        self.with_profile(grant).await
    }

    #[tracing::instrument(err, skip_all)]
    async fn list_managers(
        &self,
        caller: &MacroUserIdStr<'static>,
    ) -> Result<Vec<AccountManagerGrant>, AccountManagerError> {
        let grants = self.repo.list_for_managed(caller).await.map_err(internal)?;
        let now = Utc::now();
        // Lapsed access stays listed so its owner can renew it; a lapsed
        // approval nobody claimed is gone.
        let mut managers = Vec::with_capacity(grants.len());
        for grant in grants {
            let (grant, _) = self.settle(grant.at(now)).await?;
            let listed = match grant.status {
                AccountManagerGrantStatus::Approved | AccountManagerGrantStatus::Active => true,
                AccountManagerGrantStatus::Expired => grant.is_renewable(),
                AccountManagerGrantStatus::Pending
                | AccountManagerGrantStatus::Declined
                | AccountManagerGrantStatus::Revoked => false,
            };
            if listed {
                managers.push(self.with_profile(grant).await?);
            }
        }
        Ok(managers)
    }

    #[tracing::instrument(err, skip_all, fields(grant_id = tracing::field::Empty))]
    async fn get_pair(
        &self,
        caller: &MacroUserIdStr<'static>,
        counterparty: &MacroUserIdStr<'static>,
    ) -> Result<Option<AccountManagerGrant>, AccountManagerError> {
        let grant = self
            .repo
            .latest_between(caller, counterparty)
            .await
            .map_err(internal)?;
        if let Some(grant) = &grant {
            tracing::Span::current().record("grant_id", tracing::field::display(grant.id));
        }
        let Some(grant) = grant else {
            return Ok(None);
        };
        let (grant, _) = self.settle(grant.at(Utc::now())).await?;
        Ok(Some(self.with_profile(grant).await?))
    }

    #[tracing::instrument(err, skip(self, caller))]
    async fn respond(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        id: Uuid,
        decision: AccountManagerDecision,
        scopes: Option<ScopeSet>,
        sign_in: CallerSignIn,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        let (grant, role) = self.load(caller, id).await?;
        if grant.responder().as_ref() != caller.as_ref() {
            return Err(AccountManagerError::Forbidden(
                "only the side that didn't ask can respond",
            ));
        }
        if decision == AccountManagerDecision::Approve {
            self.require_team_allows(&grant.managed_user_id).await?;
        }

        // Declining only takes access away, so it needs neither check.
        if decision == AccountManagerDecision::Approve {
            let managed_is_agent = self.is_agent(&grant.managed_user_id).await?;
            if role == AccountManagerRole::Managed {
                Self::require_managed_consent(managed_is_agent, sign_in)?;
            }
            let (_, ended) = self.settle(grant.clone()).await?;
            if ended {
                return Err(AccountManagerError::Forbidden(NOT_TEAMMATES));
            }
            self.require_single_account_rules(
                &grant.managed_user_id,
                &grant.manager_user_id,
                managed_is_agent,
            )
            .await?;
        }

        // What the person chose is what the grant reaches: the manager can
        // accept their request, not change it.
        let scopes = match (role, scopes) {
            _ if decision == AccountManagerDecision::Decline => grant.scopes,
            (_, None) => grant.scopes,
            (AccountManagerRole::Managed, Some(scopes)) => non_empty(scopes)?,
            (AccountManagerRole::Manager, Some(scopes)) if scopes == grant.scopes => scopes,
            (AccountManagerRole::Manager, Some(_)) => {
                return Err(AccountManagerError::BadRequest(
                    "only the managed account can choose what its manager reaches",
                ));
            }
        };

        let now = Utc::now();
        let responded = self
            .repo
            .respond(
                id,
                decision,
                scopes,
                now + ACCESS_WINDOW,
                now,
                &AccountManagerActor {
                    user_id: caller,
                    credential,
                },
            )
            .await
            .map_err(Self::repo_error)?
            .ok_or(AccountManagerError::Conflict(
                "this request is no longer open",
            ))?
            .at(now);

        if decision == AccountManagerDecision::Approve {
            let recipient = match role {
                AccountManagerRole::Managed => &responded.manager_user_id,
                AccountManagerRole::Manager => &responded.managed_user_id,
            };
            // The approval stands without the message: the grant is already
            // active, and the card shows it.
            if let Err(error) = self.delivery.deliver_approval(caller, recipient, id).await {
                tracing::warn!(error = ?error, grant_id = %id, "could not post the approval");
            }
        }

        Ok(responded)
    }

    #[tracing::instrument(err, skip(self, caller))]
    async fn accept(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        id: Uuid,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        let (grant, role) = self.load(caller, id).await?;
        if role != AccountManagerRole::Manager {
            return Err(AccountManagerError::Forbidden(
                "only the manager can accept this access",
            ));
        }
        self.require_team_allows(&grant.managed_user_id).await?;

        // The pair may have parted since the approval.
        let (_, ended) = self.settle(grant.clone()).await?;
        if ended {
            return Err(AccountManagerError::Forbidden(NOT_TEAMMATES));
        }
        let managed_is_agent = self.is_agent(&grant.managed_user_id).await?;
        self.require_single_account_rules(
            &grant.managed_user_id,
            &grant.manager_user_id,
            managed_is_agent,
        )
        .await?;

        let now = Utc::now();
        // Access runs from the approval, so a late accept doesn't stretch it.
        let access_expires_at = grant.approved_at.unwrap_or(now) + ACCESS_WINDOW;
        self.repo
            .accept(
                id,
                access_expires_at,
                now,
                &AccountManagerActor {
                    user_id: caller,
                    credential,
                },
            )
            .await
            .map_err(Self::repo_error)?
            .map(|grant| grant.at(now))
            .ok_or(AccountManagerError::Conflict(
                "this access is not waiting to be accepted: it is already active, ended or expired",
            ))
    }

    #[tracing::instrument(err, skip(self, caller))]
    async fn set_scopes(
        &self,
        caller: &MacroUserIdStr<'static>,
        id: Uuid,
        scopes: ScopeSet,
        sign_in: CallerSignIn,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        let scopes = non_empty(scopes)?;
        let (_, role) = self.load(caller, id).await?;
        if role != AccountManagerRole::Managed {
            return Err(AccountManagerError::Forbidden(
                "only the managed account can change what its manager reaches; ask again for more",
            ));
        }
        // Widening what a manager reaches is the managed side's own decision,
        // like approving.
        Self::require_managed_consent(self.is_agent(caller).await?, sign_in)?;

        self.repo
            .set_scopes(id, scopes, Utc::now())
            .await
            .map_err(internal)?
            .ok_or(AccountManagerError::Conflict(
                "only an approved or active grant's access can change",
            ))
    }

    #[tracing::instrument(err, skip(self, caller))]
    async fn renew(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        id: Uuid,
        sign_in: CallerSignIn,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        let (grant, role) = self.load(caller, id).await?;
        if role != AccountManagerRole::Managed {
            return Err(AccountManagerError::Forbidden(
                "only the managed account can renew its manager's access",
            ));
        }
        // Renewing hands the account over again, so it is the managed side's
        // own decision.
        Self::require_managed_consent(self.is_agent(caller).await?, sign_in)?;
        // Lapsed access isn't settled on read, so check the pair here.
        if !self
            .repo
            .share_team(&grant.manager_user_id, &grant.managed_user_id)
            .await
            .map_err(internal)?
        {
            return Err(AccountManagerError::Forbidden(NOT_TEAMMATES));
        }

        let now = Utc::now();
        self.repo
            .renew(
                id,
                now + ACCESS_WINDOW,
                now,
                &AccountManagerActor {
                    user_id: caller,
                    credential,
                },
            )
            .await
            .map_err(internal)?
            .map(|grant| grant.at(now))
            .ok_or(AccountManagerError::Conflict(
                "only access the manager has claimed and nobody revoked can be renewed",
            ))
    }

    #[tracing::instrument(err, skip(self, caller), fields(role = tracing::field::Empty))]
    async fn revoke(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        id: Uuid,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        let (_, role) = self.load(caller, id).await?;
        tracing::Span::current().record("role", tracing::field::display(role));
        self.repo
            .revoke(
                id,
                Some(&AccountManagerActor {
                    user_id: caller,
                    credential,
                }),
            )
            .await
            .map_err(internal)?
            .map(|grant| grant.at(Utc::now()))
            .ok_or(AccountManagerError::Conflict(
                "this access has already ended",
            ))
    }

    #[tracing::instrument(err, skip_all, fields(limit = limit, count = tracing::field::Empty))]
    async fn history(
        &self,
        caller: &MacroUserIdStr<'static>,
        before: Option<HistoryCursor>,
        limit: u32,
    ) -> Result<HistoryPage<AccountManagerGrantEvent>, AccountManagerError> {
        let limit = page_size(limit);
        let rows = self
            .repo
            .list_events_for_managed(caller, before, limit + 1)
            .await
            .map_err(internal)?;
        let page = page(rows, limit);
        tracing::Span::current().record("count", page.items.len());
        Ok(page)
    }

    #[tracing::instrument(err, skip(self, caller), fields(count = tracing::field::Empty))]
    async fn grant_activity(
        &self,
        caller: &MacroUserIdStr<'static>,
        grant_id: Uuid,
        before: Option<HistoryCursor>,
        limit: u32,
    ) -> Result<HistoryPage<AccountManagerRequestRecord>, AccountManagerError> {
        // Only the managed account reads what a manager did with it; the
        // history, unlike the grant, survives the manager's deletion.
        if !self
            .repo
            .is_managed_grant(caller, grant_id)
            .await
            .map_err(internal)?
        {
            return Err(AccountManagerError::NotFound);
        }
        let limit = page_size(limit);
        let rows = self
            .repo
            .list_requests(grant_id, before, limit + 1)
            .await
            .map_err(internal)?;
        let page = page(rows, limit);
        tracing::Span::current().record("count", page.items.len());
        Ok(page)
    }

    #[tracing::instrument(err, skip_all)]
    async fn account_management(
        &self,
        caller: &MacroUserIdStr<'static>,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<AgentAccountManagement, AccountManagerError> {
        if self
            .repo
            .setting_access(caller, agent)
            .await
            .map_err(internal)?
            == SettingAccess::None
        {
            return Err(AccountManagerError::NotFound);
        }
        self.repo
            .account_management(agent, Utc::now())
            .await
            .map_err(internal)?
            .ok_or(AccountManagerError::NotFound)
    }

    #[tracing::instrument(err, skip(self, caller, agent))]
    async fn set_multiple_account_management(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        agent: &MacroUserIdStr<'static>,
        enabled: bool,
    ) -> Result<AgentAccountManagement, AccountManagerError> {
        match self
            .repo
            .setting_access(caller, agent)
            .await
            .map_err(internal)?
        {
            SettingAccess::Configure => {}
            // The agent can't widen what it may do, or open its own account.
            SettingAccess::ReadOwn => return Err(AccountManagerError::Forbidden(NOT_CONFIGURER)),
            SettingAccess::None => return Err(AccountManagerError::NotFound),
        }
        let outcome = self
            .repo
            .set_multiple_account_management(
                agent,
                enabled,
                Utc::now(),
                &AccountManagerActor {
                    user_id: caller,
                    credential,
                },
            )
            .await
            .map_err(Self::repo_error)?;
        match outcome {
            SetAccountManagement::Set(setting) => Ok(setting),
            SetAccountManagement::InUse(setting) => Err(AccountManagerError::InUse(
                setting
                    .turn_off_refusal()
                    .unwrap_or_else(|| MULTIPLE_IN_USE.to_string()),
            )),
            SetAccountManagement::NotFound => Err(AccountManagerError::NotFound),
        }
    }

    #[tracing::instrument(err, skip(self), fields(count = tracing::field::Empty))]
    async fn team_account_managers(
        &self,
        admin: TeamAdmin,
    ) -> Result<TeamAccountManagers, AccountManagerError> {
        let mut team = self
            .repo
            .team_account_managers(admin.team_id)
            .await
            .map_err(internal)?
            .ok_or(AccountManagerError::NotFound)?;
        let now = Utc::now();
        team.grants = team
            .grants
            .into_iter()
            .map(|grant| grant.at(now))
            .filter(|grant| grant.status != AccountManagerGrantStatus::Expired)
            .collect();
        tracing::Span::current().record("count", team.grants.len());
        Ok(team)
    }

    #[tracing::instrument(err, skip(self, caller), fields(revoked = tracing::field::Empty))]
    async fn set_team_enabled(
        &self,
        caller: &MacroUserIdStr<'static>,
        credential: ActorCredential,
        admin: TeamAdmin,
        enabled: bool,
    ) -> Result<TeamAccountManagers, AccountManagerError> {
        let revoked = self
            .repo
            .set_team_enabled(
                admin.team_id,
                enabled,
                &AccountManagerActor {
                    user_id: caller,
                    credential,
                },
            )
            .await
            .map_err(internal)?
            .ok_or(AccountManagerError::NotFound)?;
        tracing::Span::current().record("revoked", revoked.len());
        self.team_account_managers(admin).await
    }
}

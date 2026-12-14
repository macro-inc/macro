use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use uuid::Uuid;

use super::*;
use crate::models::{AccountManagerEventKind, AccountManagerNotice, AccountManagerNoticeKind};
use crate::models::{
    AccountManagerProfile, IDLE_WINDOW, PENDING_PER_TARGET, REQUEST_WINDOW, REQUESTS_PER_WINDOW,
    RequestLoad,
};
use crate::ports::OpenedRequest;

fn user(id: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap()
}

#[derive(Debug, thiserror::Error)]
#[error("fake repository error")]
struct FakeError;

/// Keeps grants in memory with the same state rules as the SQL.
#[derive(Clone, Default)]
struct FakeRepo {
    grants: Arc<Mutex<Vec<AccountManagerGrant>>>,
    events: Arc<Mutex<Vec<(HistoryCursor, AccountManagerGrantEvent)>>>,
    /// Accounts whose team turned account managers off.
    team_off: Arc<Mutex<HashSet<String>>>,
    /// Notices and whether each was marked sent.
    notices: Arc<Mutex<Vec<(AccountManagerNotice, bool)>>>,
    /// `(manager, managed)` pairs that don't share a team; every other pair
    /// does.
    apart: Arc<Mutex<HashSet<(String, String)>>>,
    /// Agent teammates with multiple account management on; every other
    /// agent is a single-account manager.
    multiple: Arc<Mutex<HashSet<String>>>,
    /// Setting changes recorded: agent, on or off, actor.
    setting_events: Arc<Mutex<Vec<(String, bool, String)>>>,
}

/// Whether a grant counts against the single-account rules at `now`.
fn is_open(grant: &AccountManagerGrant, now: DateTime<Utc>) -> bool {
    match grant.status {
        AccountManagerGrantStatus::Active => true,
        AccountManagerGrantStatus::Pending | AccountManagerGrantStatus::Approved => {
            grant.expires_at.is_some_and(|at| at > now)
        }
        _ => false,
    }
}

impl FakeRepo {
    /// Turn on multiple account management for an agent, as its owner would.
    fn allow_multiple(&self, agent: &str) {
        self.multiple.lock().unwrap().insert(agent.to_string());
    }

    fn part(&self, manager: &str, managed: &str) {
        self.apart
            .lock()
            .unwrap()
            .insert((manager.to_string(), managed.to_string()));
    }

    fn status(&self, id: Uuid) -> AccountManagerGrantStatus {
        let grants = self.grants.lock().unwrap();
        grants.iter().find(|grant| grant.id == id).unwrap().status
    }

    fn expire(&self, id: Uuid) {
        self.edit(id, |grant| {
            grant.expires_at = Some(Utc::now() - Duration::minutes(1));
        });
    }

    fn edit(&self, id: Uuid, change: impl FnOnce(&mut AccountManagerGrant)) {
        let mut grants = self.grants.lock().unwrap();
        change(grants.iter_mut().find(|grant| grant.id == id).unwrap());
    }

    fn insert(&self, grant: AccountManagerGrant) {
        self.grants.lock().unwrap().push(grant);
    }
}

fn is_requester(grant: &AccountManagerGrant, user: &MacroUserIdStr<'_>) -> bool {
    grant.role_of(user) == Some(grant.requested_by)
}

impl FakeRepo {
    /// Activate an unexpired grant in `from`, revoking the pair's earlier
    /// active grant, as the SQL does in one transaction.
    fn activate(
        &self,
        id: Uuid,
        from: AccountManagerGrantStatus,
        scopes: Option<ScopeSet>,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Option<AccountManagerGrant> {
        let mut grants = self.grants.lock().unwrap();
        let pair = grants
            .iter()
            .find(|grant| {
                grant.id == id
                    && grant.status == from
                    && grant.expires_at.is_some_and(|expires_at| expires_at > now)
            })
            .map(|grant| (grant.managed_user_id.clone(), grant.manager_user_id.clone()))?;
        for grant in grants.iter_mut() {
            if grant.status == AccountManagerGrantStatus::Active
                && grant.managed_user_id == pair.0
                && grant.manager_user_id == pair.1
            {
                grant.status = AccountManagerGrantStatus::Revoked;
            }
        }
        let grant = grants.iter_mut().find(|grant| grant.id == id)?;
        grant.status = AccountManagerGrantStatus::Active;
        // An active grant's `expires_at` is its access expiry.
        grant.expires_at = Some(access_expires_at);
        grant.approved_at = grant.approved_at.or(Some(now));
        grant.claimed_at = Some(now);
        if let Some(scopes) = scopes {
            grant.scopes = scopes;
        }
        Some(grant.clone())
    }

    /// Put a grant in the legacy `approved` state, as rows approved before
    /// approval activated grants are.
    fn approve_legacy(&self, id: Uuid) {
        let mut grants = self.grants.lock().unwrap();
        let grant = grants.iter_mut().find(|grant| grant.id == id).unwrap();
        grant.status = AccountManagerGrantStatus::Approved;
        grant.expires_at = Some(Utc::now() + Duration::days(1));
    }
}

impl AccountManagerRepo for FakeRepo {
    type Err = FakeError;

    async fn is_agent(&self, user: &MacroUserIdStr<'_>) -> Result<Option<bool>, FakeError> {
        Ok(match user.as_ref() {
            "macro|agent@example.com" | "macro|agent2@example.com" => Some(true),
            "macro|person@example.com" | "macro|person2@example.com" => Some(false),
            _ => None,
        })
    }

    async fn request_load(
        &self,
        requester: &MacroUserIdStr<'_>,
        target: &MacroUserIdStr<'_>,
        since: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<RequestLoad, FakeError> {
        let grants = self.grants.lock().unwrap();
        let pending = |grant: &&AccountManagerGrant| {
            grant.status == AccountManagerGrantStatus::Pending
                && grant.expires_at.is_some_and(|at| at > now)
        };
        Ok(RequestLoad {
            recent_by_requester: grants
                .iter()
                .filter(|grant| is_requester(grant, requester) && grant.created_at > since)
                .count() as u32,
            pending_for_target: grants
                .iter()
                .filter(pending)
                .filter(|grant| grant.responder().as_ref() == target.as_ref())
                .count() as u32,
            pair_pending: grants
                .iter()
                .filter(pending)
                .any(|grant| grant.role_of(requester).is_some() && grant.role_of(target).is_some()),
        })
    }

    async fn share_team(
        &self,
        manager: &MacroUserIdStr<'_>,
        managed: &MacroUserIdStr<'_>,
    ) -> Result<bool, FakeError> {
        Ok(!self
            .apart
            .lock()
            .unwrap()
            .contains(&(manager.as_ref().to_string(), managed.as_ref().to_string())))
    }

    async fn manager_profile(
        &self,
        _manager: &MacroUserIdStr<'_>,
    ) -> Result<Option<AccountManagerProfile>, FakeError> {
        Ok(Some(AccountManagerProfile {
            team_id: Uuid::nil(),
            team_name: "Team".to_string(),
            created_by_user_id: Some(user(OWNER)),
        }))
    }

    async fn open_request(
        &self,
        id: Uuid,
        managed: &MacroUserIdStr<'_>,
        manager: &MacroUserIdStr<'_>,
        requested_by: AccountManagerRole,
        scopes: ScopeSet,
        rescope: bool,
        expires_at: DateTime<Utc>,
        _actor: &AccountManagerActor<'_>,
    ) -> Result<OpenedRequest, FakeError> {
        let mut grants = self.grants.lock().unwrap();
        let pending = grants.iter_mut().find(|grant| {
            grant.status == AccountManagerGrantStatus::Pending
                && grant.managed_user_id.as_ref() == managed.as_ref()
                && grant.manager_user_id.as_ref() == manager.as_ref()
        });
        if let Some(grant) = pending {
            if rescope && grant.requested_by == requested_by {
                grant.scopes = scopes;
            }
            return Ok(OpenedRequest {
                grant: grant.clone(),
                created: false,
            });
        }

        let grant = AccountManagerGrant {
            id,
            managed_user_id: MacroUserIdStr::parse_from_str(managed.as_ref())
                .unwrap()
                .into_owned(),
            manager_user_id: MacroUserIdStr::parse_from_str(manager.as_ref())
                .unwrap()
                .into_owned(),
            requested_by,
            status: AccountManagerGrantStatus::Pending,
            expires_at: Some(expires_at),
            idle_expires_at: None,
            created_at: Utc::now(),
            approved_at: None,
            renewed_at: None,
            claimed_at: None,
            last_used_at: None,
            scopes,
            manager_profile: None,
        };
        grants.push(grant.clone());
        Ok(OpenedRequest {
            grant,
            created: true,
        })
    }

    async fn get(&self, id: Uuid) -> Result<Option<AccountManagerGrant>, FakeError> {
        let grants = self.grants.lock().unwrap();
        Ok(grants.iter().find(|grant| grant.id == id).cloned())
    }

    async fn list_for_managed(
        &self,
        managed: &MacroUserIdStr<'_>,
    ) -> Result<Vec<AccountManagerGrant>, FakeError> {
        let grants = self.grants.lock().unwrap();
        Ok(grants
            .iter()
            .filter(|grant| grant.managed_user_id.as_ref() == managed.as_ref())
            .filter(|grant| {
                matches!(
                    grant.status,
                    AccountManagerGrantStatus::Approved | AccountManagerGrantStatus::Active
                )
            })
            .cloned()
            .collect())
    }

    async fn latest_between(
        &self,
        user: &MacroUserIdStr<'_>,
        counterparty: &MacroUserIdStr<'_>,
    ) -> Result<Option<AccountManagerGrant>, FakeError> {
        let grants = self.grants.lock().unwrap();
        Ok(grants
            .iter()
            .filter(|grant| {
                grant.role_of(user).is_some()
                    && grant.role_of(counterparty).is_some()
                    && user.as_ref() != counterparty.as_ref()
            })
            .max_by_key(|grant| (grant.created_at, grant.id))
            .cloned())
    }

    async fn respond(
        &self,
        id: Uuid,
        decision: AccountManagerDecision,
        scopes: ScopeSet,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
        _actor: &AccountManagerActor<'_>,
    ) -> Result<Option<AccountManagerGrant>, FakeError> {
        match decision {
            AccountManagerDecision::Approve => Ok(self.activate(
                id,
                AccountManagerGrantStatus::Pending,
                Some(scopes),
                access_expires_at,
                now,
            )),
            AccountManagerDecision::Decline => {
                let mut grants = self.grants.lock().unwrap();
                let Some(grant) = grants.iter_mut().find(|grant| {
                    grant.id == id
                        && grant.status == AccountManagerGrantStatus::Pending
                        && grant.expires_at.is_some_and(|expires_at| expires_at > now)
                }) else {
                    return Ok(None);
                };
                grant.status = AccountManagerGrantStatus::Declined;
                grant.expires_at = None;
                Ok(Some(grant.clone()))
            }
        }
    }

    async fn accept(
        &self,
        id: Uuid,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
        _actor: &AccountManagerActor<'_>,
    ) -> Result<Option<AccountManagerGrant>, FakeError> {
        Ok(self.activate(
            id,
            AccountManagerGrantStatus::Approved,
            None,
            access_expires_at,
            now,
        ))
    }

    async fn set_scopes(
        &self,
        id: Uuid,
        scopes: ScopeSet,
        now: DateTime<Utc>,
    ) -> Result<Option<AccountManagerGrant>, FakeError> {
        let mut grants = self.grants.lock().unwrap();
        let Some(grant) = grants.iter_mut().find(|grant| {
            grant.id == id
                && (grant.status == AccountManagerGrantStatus::Active
                    || (grant.status == AccountManagerGrantStatus::Approved
                        && grant.expires_at.is_some_and(|expires_at| expires_at > now)))
        }) else {
            return Ok(None);
        };
        grant.scopes = scopes;
        Ok(Some(grant.clone()))
    }

    async fn renew(
        &self,
        id: Uuid,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
        _actor: &AccountManagerActor<'_>,
    ) -> Result<Option<AccountManagerGrant>, FakeError> {
        let mut grants = self.grants.lock().unwrap();
        let Some(grant) = grants
            .iter_mut()
            .find(|grant| grant.id == id && grant.status == AccountManagerGrantStatus::Active)
        else {
            return Ok(None);
        };
        grant.expires_at = Some(access_expires_at);
        grant.renewed_at = Some(now);
        Ok(Some(grant.clone()))
    }

    async fn revoke(
        &self,
        id: Uuid,
        _actor: Option<&AccountManagerActor<'_>>,
    ) -> Result<Option<AccountManagerGrant>, FakeError> {
        let mut grants = self.grants.lock().unwrap();
        let Some(grant) = grants.iter_mut().find(|grant| {
            grant.id == id
                && matches!(
                    grant.status,
                    AccountManagerGrantStatus::Pending
                        | AccountManagerGrantStatus::Approved
                        | AccountManagerGrantStatus::Active
                )
        }) else {
            return Ok(None);
        };
        grant.status = AccountManagerGrantStatus::Revoked;
        grant.expires_at = None;
        Ok(Some(grant.clone()))
    }

    async fn list_events_for_managed(
        &self,
        _managed: &MacroUserIdStr<'_>,
        _before: Option<HistoryCursor>,
        limit: u32,
    ) -> Result<Vec<(HistoryCursor, AccountManagerGrantEvent)>, FakeError> {
        let events = self.events.lock().unwrap();
        Ok(events.iter().take(limit as usize).cloned().collect())
    }

    async fn is_managed_grant(
        &self,
        managed: &MacroUserIdStr<'_>,
        grant_id: Uuid,
    ) -> Result<bool, FakeError> {
        let grants = self.grants.lock().unwrap();
        Ok(grants.iter().any(|grant| {
            grant.id == grant_id && grant.managed_user_id.as_ref() == managed.as_ref()
        }))
    }

    async fn list_requests(
        &self,
        _grant_id: Uuid,
        _before: Option<HistoryCursor>,
        _limit: u32,
    ) -> Result<Vec<(HistoryCursor, AccountManagerRequestRecord)>, FakeError> {
        Ok(Vec::new())
    }

    async fn team_allows(&self, managed: &MacroUserIdStr<'_>) -> Result<bool, FakeError> {
        Ok(!self.team_off.lock().unwrap().contains(managed.as_ref()))
    }

    async fn team_account_managers(
        &self,
        team_id: Uuid,
    ) -> Result<Option<TeamAccountManagers>, FakeError> {
        if team_id != TEAM {
            return Ok(None);
        }
        let enabled = !self.team_off.lock().unwrap().contains(PERSON);
        let grants = self
            .grants
            .lock()
            .unwrap()
            .iter()
            .filter(|grant| grant.managed_user_id.as_ref() == PERSON)
            .filter(|grant| {
                matches!(
                    grant.status,
                    AccountManagerGrantStatus::Approved | AccountManagerGrantStatus::Active
                )
            })
            .cloned()
            .collect();
        Ok(Some(TeamAccountManagers {
            team_id,
            enabled,
            grants,
            agents: Vec::new(),
        }))
    }

    /// The team is `TEAM`, and `PERSON` is its only member.
    async fn set_team_enabled(
        &self,
        team_id: Uuid,
        enabled: bool,
        _actor: &AccountManagerActor<'_>,
    ) -> Result<Option<Vec<Uuid>>, FakeError> {
        if team_id != TEAM {
            return Ok(None);
        }
        if enabled {
            self.team_off.lock().unwrap().remove(PERSON);
            return Ok(Some(Vec::new()));
        }
        self.team_off.lock().unwrap().insert(PERSON.to_string());
        let mut revoked = Vec::new();
        for grant in self.grants.lock().unwrap().iter_mut() {
            if grant.managed_user_id.as_ref() == PERSON
                && matches!(
                    grant.status,
                    AccountManagerGrantStatus::Pending
                        | AccountManagerGrantStatus::Approved
                        | AccountManagerGrantStatus::Active
                )
            {
                grant.status = AccountManagerGrantStatus::Revoked;
                revoked.push(grant.id);
            }
        }
        Ok(Some(revoked))
    }

    async fn unnotified(&self, limit: u32) -> Result<Vec<AccountManagerNotice>, FakeError> {
        Ok(self
            .notices
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, sent)| !sent)
            .take(limit as usize)
            .map(|(notice, _)| notice.clone())
            .collect())
    }

    async fn mark_notified(&self, event_id: i64) -> Result<(), FakeError> {
        for (notice, sent) in self.notices.lock().unwrap().iter_mut() {
            if notice.event_id == event_id {
                *sent = true;
            }
        }
        Ok(())
    }

    async fn multiple_account_management(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<bool>, FakeError> {
        Ok(match agent.as_ref() {
            AGENT | AGENT_2 => Some(self.multiple.lock().unwrap().contains(agent.as_ref())),
            _ => None,
        })
    }

    async fn manages_another(
        &self,
        manager: &MacroUserIdStr<'_>,
        managed: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
    ) -> Result<bool, FakeError> {
        Ok(self.grants.lock().unwrap().iter().any(|grant| {
            grant.manager_user_id.as_ref() == manager.as_ref()
                && grant.managed_user_id.as_ref() != managed.as_ref()
                && is_open(grant, now)
        }))
    }

    async fn account_management(
        &self,
        agent: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
    ) -> Result<Option<AgentAccountManagement>, FakeError> {
        let Some(multiple) = self.multiple_account_management(agent).await? else {
            return Ok(None);
        };
        let grants = self.grants.lock().unwrap();
        let managed_accounts = grants
            .iter()
            .filter(|grant| grant.manager_user_id.as_ref() == agent.as_ref() && is_open(grant, now))
            .map(|grant| grant.managed_user_id.as_ref().to_string())
            .collect::<HashSet<_>>()
            .len() as u32;
        let managers = grants
            .iter()
            .filter(|grant| grant.managed_user_id.as_ref() == agent.as_ref() && is_open(grant, now))
            .count() as u32;
        Ok(Some(AgentAccountManagement {
            agent_user_id: MacroUserIdStr::parse_from_str(agent.as_ref())
                .unwrap()
                .into_owned(),
            multiple_account_management: multiple,
            managed_accounts,
            managers,
        }))
    }

    /// `OWNER` configures both agents; each agent reads its own.
    async fn setting_access(
        &self,
        caller: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<SettingAccess, FakeError> {
        if !matches!(agent.as_ref(), AGENT | AGENT_2) {
            return Ok(SettingAccess::None);
        }
        Ok(match caller.as_ref() {
            OWNER => SettingAccess::Configure,
            caller if caller == agent.as_ref() => SettingAccess::ReadOwn,
            _ => SettingAccess::None,
        })
    }

    async fn set_multiple_account_management(
        &self,
        agent: &MacroUserIdStr<'_>,
        enabled: bool,
        now: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> Result<SetAccountManagement, FakeError> {
        let Some(before) = self.account_management(agent, now).await? else {
            return Ok(SetAccountManagement::NotFound);
        };
        if !enabled && before.turn_off_refusal().is_some() {
            return Ok(SetAccountManagement::InUse(before));
        }
        if before.multiple_account_management != enabled {
            let mut multiple = self.multiple.lock().unwrap();
            if enabled {
                multiple.insert(agent.as_ref().to_string());
            } else {
                multiple.remove(agent.as_ref());
            }
            self.setting_events.lock().unwrap().push((
                agent.as_ref().to_string(),
                enabled,
                actor.user_id.as_ref().to_string(),
            ));
        }
        Ok(SetAccountManagement::Set(AgentAccountManagement {
            multiple_account_management: enabled,
            ..before
        }))
    }

    fn broken_rule(_error: &FakeError) -> Option<SingleAccountRule> {
        None
    }
}

/// A delivered post: the DM's two accounts and the message kind.

#[derive(Clone, Default)]
struct FakeNotifier {
    /// Grant ids that fail to send.
    failing: Arc<Mutex<HashSet<Uuid>>>,
    sent: Arc<Mutex<Vec<(Uuid, AccountManagerNoticeKind)>>>,
}

impl AccountManagerNotifier for FakeNotifier {
    async fn notify(&self, notice: &AccountManagerNotice) -> Result<(), rootcause::Report> {
        if self.failing.lock().unwrap().contains(&notice.grant_id) {
            return Err(rootcause::report!("ingress refused"));
        }
        self.sent
            .lock()
            .unwrap()
            .push((notice.grant_id, notice.kind));
        Ok(())
    }
}

/// Each post: sender, recipient and kind.
type Posts = Arc<Mutex<Vec<(String, String, &'static str)>>>;

#[derive(Clone, Default)]
struct FakeDelivery {
    fail: Arc<Mutex<bool>>,
    posts: Posts,
}

impl FakeDelivery {
    fn record(
        &self,
        sender: &MacroUserIdStr<'_>,
        recipient: &MacroUserIdStr<'_>,
        kind: &'static str,
    ) -> Result<(), rootcause::Report> {
        if *self.fail.lock().unwrap() {
            return Err(rootcause::report!("delivery failed"));
        }
        self.posts.lock().unwrap().push((
            sender.as_ref().to_string(),
            recipient.as_ref().to_string(),
            kind,
        ));
        Ok(())
    }
}

impl AccountManagerDelivery for FakeDelivery {
    async fn deliver_request(
        &self,
        sender: &MacroUserIdStr<'static>,
        recipient: &MacroUserIdStr<'static>,
        _grant_id: Uuid,
    ) -> Result<(), rootcause::Report> {
        self.record(sender, recipient, "request")
    }

    async fn deliver_approval(
        &self,
        sender: &MacroUserIdStr<'static>,
        recipient: &MacroUserIdStr<'static>,
        _grant_id: Uuid,
    ) -> Result<(), rootcause::Report> {
        self.record(sender, recipient, "approval")
    }
}

type TestService = AccountManagerServiceImpl<FakeRepo, FakeDelivery, FakeNotifier>;

fn service_with_notifier() -> (TestService, FakeRepo, FakeDelivery, FakeNotifier) {
    let repo = FakeRepo::default();
    let delivery = FakeDelivery::default();
    let notifier = FakeNotifier::default();
    (
        AccountManagerServiceImpl::new(repo.clone(), delivery.clone(), notifier.clone()),
        repo,
        delivery,
        notifier,
    )
}

fn service() -> (TestService, FakeRepo, FakeDelivery) {
    let (service, repo, delivery, _) = service_with_notifier();
    (service, repo, delivery)
}

const TEAM: Uuid = Uuid::from_u128(0x7465_616d);

const AGENT: &str = "macro|agent@example.com";
const AGENT_2: &str = "macro|agent2@example.com";
const PERSON: &str = "macro|person@example.com";
const PERSON_2: &str = "macro|person2@example.com";
const OWNER: &str = "macro|owner@example.com";

/// A person in their own signed-in session.
const SESSION: CallerSignIn = CallerSignIn::PersonalSession;
/// An API key, an API JWT, or a program's credential.
const KEY: CallerSignIn = CallerSignIn::Other;

/// How each side signs in in the normal flow: the person in the app, the
/// agent with its API key.
/// How `user` signs in in the normal flow: a person in the app, an agent with
/// its API key.
fn signs_in(user: &str) -> CallerSignIn {
    if user.starts_with("macro|person") {
        SESSION
    } else {
        KEY
    }
}

fn sign_in(role: AccountManagerRole) -> CallerSignIn {
    match role {
        AccountManagerRole::Managed => SESSION,
        AccountManagerRole::Manager => KEY,
    }
}

#[tokio::test]
async fn an_agent_can_ask_to_manage_a_person() {
    let (service, _, delivery) = service();

    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    assert_eq!(grant.manager_user_id.as_ref(), AGENT);
    assert_eq!(grant.managed_user_id.as_ref(), PERSON);
    assert_eq!(grant.requested_by, AccountManagerRole::Manager);
    assert_eq!(
        delivery.posts.lock().unwrap().as_slice(),
        [(AGENT.to_string(), PERSON.to_string(), "request")]
    );
}

#[tokio::test]
async fn a_person_can_ask_an_agent_to_manage_them() {
    let (service, _, _) = service();

    let grant = service
        .request(
            &user(PERSON),
            ActorCredential::Session,
            &user(AGENT),
            AccountManagerRole::Managed,
            None,
            SESSION,
        )
        .await
        .unwrap();

    assert_eq!(grant.manager_user_id.as_ref(), AGENT);
    assert_eq!(grant.requested_by, AccountManagerRole::Managed);
}

#[tokio::test]
async fn a_single_account_managers_own_account_cannot_be_managed() {
    let (service, _, delivery) = service();

    let offered = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(AGENT_2),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await;
    let asked = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(AGENT_2),
            AccountManagerRole::Managed,
            None,
            SESSION,
        )
        .await;

    assert!(matches!(
        offered,
        Err(AccountManagerError::Forbidden(SINGLE_ACCOUNT_MANAGED))
    ));
    assert!(matches!(
        asked,
        Err(AccountManagerError::Forbidden(SINGLE_ACCOUNT_MANAGED))
    ));
    assert!(delivery.posts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_person_can_never_be_the_manager() {
    let (service, _, delivery) = service();

    let offered = service
        .request(
            &user(PERSON),
            ActorCredential::Session,
            &user(PERSON_2),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await;
    let asked = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Managed,
            None,
            SESSION,
        )
        .await;

    assert!(matches!(offered, Err(AccountManagerError::BadRequest(_))));
    assert!(matches!(asked, Err(AccountManagerError::BadRequest(_))));
    assert!(delivery.posts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn asking_again_returns_the_pending_request_without_reposting() {
    let (service, _, delivery) = service();

    let first = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    let second = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    assert_eq!(first.id, second.id);
    assert_eq!(delivery.posts.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_request_that_could_not_be_delivered_does_not_block_a_retry() {
    let (service, _, delivery) = service();
    *delivery.fail.lock().unwrap() = true;

    let failed = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await;
    assert!(matches!(failed, Err(AccountManagerError::Internal(_))));

    *delivery.fail.lock().unwrap() = false;
    service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    assert_eq!(delivery.posts.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn only_the_side_that_did_not_ask_can_respond() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    let by_requester = service
        .respond(
            &user(AGENT),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            KEY,
        )
        .await;
    let by_stranger = service
        .respond(
            &user(PERSON_2),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await;

    assert!(matches!(
        by_requester,
        Err(AccountManagerError::Forbidden(_))
    ));
    assert!(matches!(by_stranger, Err(AccountManagerError::NotFound)));
}

#[tokio::test]
async fn an_expired_request_cannot_be_approved_and_reads_as_expired() {
    let (service, repo, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    repo.expire(grant.id);

    let response = service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await;
    let read = service.get(&user(PERSON), grant.id).await.unwrap();

    assert!(matches!(response, Err(AccountManagerError::Conflict(_))));
    assert_eq!(read.status, AccountManagerGrantStatus::Expired);
}

#[tokio::test]
async fn approval_activates_the_grant_in_either_direction_and_tells_the_other_side() {
    for (asker, responder, role) in [
        (AGENT, PERSON, AccountManagerRole::Manager),
        (PERSON, AGENT, AccountManagerRole::Managed),
    ] {
        let (service, _, delivery) = service();
        let grant = service
            .request(
                &user(asker),
                ActorCredential::Session,
                &user(responder),
                role,
                None,
                sign_in(role),
            )
            .await
            .unwrap();

        let approved = service
            .respond(
                &user(responder),
                ActorCredential::Session,
                grant.id,
                AccountManagerDecision::Approve,
                None,
                signs_in(responder),
            )
            .await
            .unwrap();

        assert_eq!(
            approved.status,
            AccountManagerGrantStatus::Active,
            "{asker}"
        );
        // An active grant's `expires_at` is its access expiry.
        assert!(approved.expires_at.is_some(), "{asker}");
        assert!(approved.claimed_at.is_some(), "{asker}");
        assert_eq!(
            delivery.posts.lock().unwrap().last().unwrap(),
            &(responder.to_string(), asker.to_string(), "approval")
        );
        // Already active: nothing left to approve or accept.
        let again = service
            .respond(
                &user(responder),
                ActorCredential::Session,
                grant.id,
                AccountManagerDecision::Approve,
                None,
                signs_in(responder),
            )
            .await;
        assert!(matches!(again, Err(AccountManagerError::Conflict(_))));
        let accept = service
            .accept(&user(AGENT), ActorCredential::UserApiKey, grant.id)
            .await;
        assert!(matches!(accept, Err(AccountManagerError::Conflict(_))));
    }
}

#[tokio::test]
async fn approval_revokes_the_pairs_earlier_active_grant() {
    let (service, repo, _) = service();
    let first = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            first.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await
        .unwrap();
    let second = service
        .request(
            &user(PERSON),
            ActorCredential::Session,
            &user(AGENT),
            AccountManagerRole::Managed,
            None,
            SESSION,
        )
        .await
        .unwrap();
    service
        .respond(
            &user(AGENT),
            ActorCredential::UserApiKey,
            second.id,
            AccountManagerDecision::Approve,
            None,
            KEY,
        )
        .await
        .unwrap();

    let first = repo.get(first.id).await.unwrap().unwrap();
    let second = repo.get(second.id).await.unwrap().unwrap();
    assert_eq!(first.status, AccountManagerGrantStatus::Revoked);
    assert_eq!(second.status, AccountManagerGrantStatus::Active);
}

#[tokio::test]
async fn only_the_manager_accepts_a_legacy_approval_once() {
    let (service, repo, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    repo.approve_legacy(grant.id);

    let by_managed = service
        .accept(&user(PERSON), ActorCredential::UserApiKey, grant.id)
        .await;
    let by_stranger = service
        .accept(&user(AGENT_2), ActorCredential::UserApiKey, grant.id)
        .await;
    let accepted = service
        .accept(&user(AGENT), ActorCredential::UserApiKey, grant.id)
        .await
        .unwrap();
    let again = service
        .accept(&user(AGENT), ActorCredential::UserApiKey, grant.id)
        .await;

    assert!(matches!(by_managed, Err(AccountManagerError::Forbidden(_))));
    assert!(matches!(by_stranger, Err(AccountManagerError::NotFound)));
    assert_eq!(accepted.status, AccountManagerGrantStatus::Active);
    assert!(accepted.claimed_at.is_some());
    assert!(matches!(again, Err(AccountManagerError::Conflict(_))));
}

#[tokio::test]
async fn a_pending_or_declined_request_cannot_be_accepted() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(PERSON),
            ActorCredential::Session,
            &user(AGENT),
            AccountManagerRole::Managed,
            None,
            SESSION,
        )
        .await
        .unwrap();

    let pending = service
        .accept(&user(AGENT), ActorCredential::UserApiKey, grant.id)
        .await;
    assert!(matches!(pending, Err(AccountManagerError::Conflict(_))));

    service
        .respond(
            &user(AGENT),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Decline,
            None,
            KEY,
        )
        .await
        .unwrap();
    let declined = service
        .accept(&user(AGENT), ActorCredential::UserApiKey, grant.id)
        .await;
    assert!(matches!(declined, Err(AccountManagerError::Conflict(_))));
}

#[tokio::test]
async fn a_failed_approval_message_does_not_undo_the_approval() {
    let (service, _, delivery) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    *delivery.fail.lock().unwrap() = true;

    let approved = service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await
        .unwrap();

    assert_eq!(approved.status, AccountManagerGrantStatus::Active);
}

#[tokio::test]
async fn either_side_can_revoke_but_a_stranger_cannot() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    let by_stranger = service
        .revoke(&user(PERSON_2), ActorCredential::Session, grant.id)
        .await;
    assert!(matches!(by_stranger, Err(AccountManagerError::NotFound)));

    let revoked = service
        .revoke(&user(PERSON), ActorCredential::Session, grant.id)
        .await
        .unwrap();
    assert_eq!(revoked.status, AccountManagerGrantStatus::Revoked);

    let again = service
        .revoke(&user(AGENT), ActorCredential::Session, grant.id)
        .await;
    assert!(matches!(again, Err(AccountManagerError::Conflict(_))));
}

#[tokio::test]
async fn a_pair_with_no_grant_reads_as_none() {
    let (service, _, _) = service();

    let pair = service.get_pair(&user(PERSON), &user(AGENT)).await.unwrap();

    assert!(pair.is_none());
}

#[tokio::test]
async fn either_side_reads_the_pair_whoever_asked() {
    for (asker, other, role) in [
        (AGENT, PERSON, AccountManagerRole::Manager),
        (PERSON, AGENT, AccountManagerRole::Managed),
    ] {
        let (service, _, _) = service();
        let grant = service
            .request(
                &user(asker),
                ActorCredential::Session,
                &user(other),
                role,
                None,
                sign_in(role),
            )
            .await
            .unwrap();

        let by_asker = service.get_pair(&user(asker), &user(other)).await.unwrap();
        let by_other = service.get_pair(&user(other), &user(asker)).await.unwrap();

        assert_eq!(by_asker.unwrap().id, grant.id, "{asker}");
        let by_other = by_other.unwrap();
        assert_eq!(by_other.id, grant.id, "{asker}");
        assert_eq!(by_other.status, AccountManagerGrantStatus::Pending);
    }
}

#[tokio::test]
async fn the_pair_shows_the_newest_grant_and_ignores_other_pairs() {
    let (service, repo, _) = service();
    // The agent asks a second person below.
    repo.allow_multiple(AGENT);
    let old = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    service
        .revoke(&user(PERSON), ActorCredential::Session, old.id)
        .await
        .unwrap();
    let new = service
        .request(
            &user(PERSON),
            ActorCredential::Session,
            &user(AGENT),
            AccountManagerRole::Managed,
            None,
            SESSION,
        )
        .await
        .unwrap();
    service
        .request(
            &user(AGENT_2),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON_2),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    let pair = service
        .get_pair(&user(PERSON), &user(AGENT))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(pair.id, new.id);
    assert_eq!(pair.requested_by, AccountManagerRole::Managed);
}

#[tokio::test]
async fn a_lapsed_request_reads_as_expired_in_the_pair() {
    let (service, repo, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    repo.expire(grant.id);

    let pair = service
        .get_pair(&user(PERSON), &user(AGENT))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(pair.status, AccountManagerGrantStatus::Expired);
}

fn event(id: i64) -> (HistoryCursor, AccountManagerGrantEvent) {
    let occurred_at = Utc::now();
    (
        HistoryCursor { occurred_at, id },
        AccountManagerGrantEvent {
            grant_id: Uuid::now_v7(),
            kind: AccountManagerEventKind::Requested,
            manager_user_id: None,
            actor_role: None,
            actor_credential: ActorCredential::System,
            related_grant_id: None,
            occurred_at,
        },
    )
}

#[tokio::test]
async fn history_pages_hand_back_a_cursor_only_while_more_remain() {
    let (service, repo, _) = service();
    repo.events.lock().unwrap().extend((1..=3).map(event));

    let first = service.history(&user(PERSON), None, 2).await.unwrap();
    assert_eq!(first.items.len(), 2);
    assert_eq!(first.next_cursor.map(|cursor| cursor.id), Some(2));

    let all = service.history(&user(PERSON), None, 3).await.unwrap();
    assert_eq!(all.items.len(), 3);
    assert!(all.next_cursor.is_none());
}

#[tokio::test]
async fn only_the_managed_account_reads_a_grants_activity() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    let by_managed = service
        .grant_activity(&user(PERSON), grant.id, None, 10)
        .await;
    let by_manager = service
        .grant_activity(&user(AGENT), grant.id, None, 10)
        .await;
    let by_stranger = service
        .grant_activity(&user(PERSON_2), grant.id, None, 10)
        .await;

    assert!(by_managed.is_ok());
    assert!(matches!(by_manager, Err(AccountManagerError::NotFound)));
    assert!(matches!(by_stranger, Err(AccountManagerError::NotFound)));
}

#[test]
fn a_cursor_survives_its_round_trip() {
    let cursor = HistoryCursor {
        occurred_at: DateTime::from_timestamp_micros(1_765_000_000_123_456).unwrap(),
        id: 42,
    };
    assert_eq!(HistoryCursor::decode(&cursor.encode()), Some(cursor));
    assert_eq!(HistoryCursor::decode("nope"), None);
}

fn notice(event_id: i64, grant_id: Uuid, kind: AccountManagerNoticeKind) -> AccountManagerNotice {
    AccountManagerNotice {
        event_id,
        grant_id,
        kind,
        managed_user_id: user(PERSON),
        manager_user_id: user(AGENT),
        manager_name: Some("Helper".to_string()),
    }
}

#[tokio::test]
async fn each_notice_is_sent_once() {
    let (service, repo, _, notifier) = service_with_notifier();
    let grant = Uuid::now_v7();
    repo.notices.lock().unwrap().extend([
        (notice(1, grant, AccountManagerNoticeKind::Approved), false),
        (notice(2, grant, AccountManagerNoticeKind::Claimed), false),
        (notice(3, grant, AccountManagerNoticeKind::FirstUsed), false),
    ]);

    assert_eq!(service.send_notices().await.unwrap(), 3);
    assert_eq!(service.send_notices().await.unwrap(), 0);

    assert_eq!(
        notifier.sent.lock().unwrap().as_slice(),
        [
            (grant, AccountManagerNoticeKind::Approved),
            (grant, AccountManagerNoticeKind::Claimed),
            (grant, AccountManagerNoticeKind::FirstUsed),
        ]
    );
}

#[tokio::test]
async fn a_notice_that_fails_is_retried_and_does_not_hold_up_the_others() {
    let (service, repo, _, notifier) = service_with_notifier();
    let failing = Uuid::now_v7();
    let other = Uuid::now_v7();
    repo.notices.lock().unwrap().extend([
        (notice(1, failing, AccountManagerNoticeKind::Claimed), false),
        (notice(2, other, AccountManagerNoticeKind::Claimed), false),
    ]);
    notifier.failing.lock().unwrap().insert(failing);

    assert_eq!(service.send_notices().await.unwrap(), 1);
    notifier.failing.lock().unwrap().clear();
    assert_eq!(service.send_notices().await.unwrap(), 1);
    assert_eq!(service.send_notices().await.unwrap(), 0);

    assert_eq!(
        notifier.sent.lock().unwrap().as_slice(),
        [
            (other, AccountManagerNoticeKind::Claimed),
            (failing, AccountManagerNoticeKind::Claimed),
        ]
    );
}

#[tokio::test]
async fn a_team_that_turned_account_managers_off_refuses_asking_approving_and_accepting() {
    let (service, repo, _) = service();
    let pending = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    let approved = service
        .request(
            &user(AGENT_2),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    repo.approve_legacy(approved.id);
    repo.team_off.lock().unwrap().insert(PERSON.to_string());

    let ask = service
        .request(
            &user(PERSON),
            ActorCredential::Session,
            &user(AGENT),
            AccountManagerRole::Managed,
            None,
            SESSION,
        )
        .await;
    assert!(matches!(
        ask,
        Err(AccountManagerError::Forbidden(TEAM_DISABLED))
    ));
    let approve = service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            pending.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await;
    assert!(matches!(
        approve,
        Err(AccountManagerError::Forbidden(TEAM_DISABLED))
    ));
    let accept = service
        .accept(&user(AGENT_2), ActorCredential::UserApiKey, approved.id)
        .await;
    assert!(matches!(
        accept,
        Err(AccountManagerError::Forbidden(TEAM_DISABLED))
    ));

    // Saying no is always allowed.
    let declined = service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            pending.id,
            AccountManagerDecision::Decline,
            None,
            SESSION,
        )
        .await
        .unwrap();
    assert_eq!(declined.status, AccountManagerGrantStatus::Declined);
}

#[tokio::test]
async fn turning_account_managers_off_revokes_the_teams_grants() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::Session,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await
        .unwrap();
    let admin = TeamAdmin { team_id: TEAM };

    let before = service.team_account_managers(admin).await.unwrap();
    assert!(before.enabled);
    assert_eq!(before.grants.len(), 1);

    let after = service
        .set_team_enabled(&user(PERSON_2), ActorCredential::Session, admin, false)
        .await
        .unwrap();
    assert!(!after.enabled);
    assert!(after.grants.is_empty());
    let revoked = service.get(&user(PERSON), grant.id).await.unwrap();
    assert_eq!(revoked.status, AccountManagerGrantStatus::Revoked);

    let other_team = service
        .team_account_managers(TeamAdmin {
            team_id: Uuid::now_v7(),
        })
        .await;
    assert!(matches!(other_team, Err(AccountManagerError::NotFound)));
}

fn past_request(
    manager: &'static str,
    managed: &'static str,
    status: AccountManagerGrantStatus,
) -> AccountManagerGrant {
    AccountManagerGrant {
        id: Uuid::now_v7(),
        managed_user_id: user(managed),
        manager_user_id: user(manager),
        requested_by: AccountManagerRole::Manager,
        status,
        expires_at: (status == AccountManagerGrantStatus::Pending)
            .then(|| Utc::now() + Duration::days(1)),
        idle_expires_at: None,
        created_at: Utc::now() - Duration::minutes(5),
        approved_at: None,
        renewed_at: None,
        claimed_at: None,
        last_used_at: None,
        manager_profile: None,
        scopes: ScopeSet::ALL,
    }
}

async fn active_grant() -> (TestService, FakeRepo, AccountManagerGrant) {
    let (service, repo, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    let approved = service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await
        .unwrap();
    (service, repo, approved)
}

#[tokio::test]
async fn approval_activates_access_for_thirty_days() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    let approved = service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await
        .unwrap();

    assert_eq!(approved.status, AccountManagerGrantStatus::Active);
    let window = approved.expires_at.unwrap() - approved.approved_at.unwrap();
    assert_eq!(window, Duration::days(30));
}

#[tokio::test]
async fn active_access_lasts_thirty_days_from_approval_and_carries_an_idle_deadline() {
    let (_, _, grant) = active_grant().await;

    assert_eq!(grant.status, AccountManagerGrantStatus::Active);
    assert_eq!(
        grant.expires_at.unwrap() - grant.approved_at.unwrap(),
        Duration::days(30)
    );
    assert_eq!(
        grant.idle_expires_at.unwrap() - grant.claimed_at.unwrap(),
        Duration::days(7)
    );
}

#[tokio::test]
async fn lapsed_access_reads_as_expired_stays_listed_and_its_owner_renews_it() {
    let (service, repo, grant) = active_grant().await;
    repo.expire(grant.id);

    let listed = service.list_managers(&user(PERSON)).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].status, AccountManagerGrantStatus::Expired);

    let by_manager = service
        .renew(&user(AGENT), ActorCredential::Session, grant.id, SESSION)
        .await;
    let by_stranger = service
        .renew(&user(PERSON_2), ActorCredential::Session, grant.id, SESSION)
        .await;
    assert!(matches!(by_manager, Err(AccountManagerError::Forbidden(_))));
    assert!(matches!(by_stranger, Err(AccountManagerError::NotFound)));

    let renewed = service
        .renew(&user(PERSON), ActorCredential::Session, grant.id, SESSION)
        .await
        .unwrap();
    assert_eq!(renewed.status, AccountManagerGrantStatus::Active);
    assert!(renewed.expires_at.unwrap() > Utc::now() + Duration::days(29));
}

#[tokio::test]
async fn idle_access_reads_as_expired_until_renewed() {
    let (service, repo, grant) = active_grant().await;
    let long_ago = Utc::now() - IDLE_WINDOW - Duration::minutes(1);
    repo.edit(grant.id, |grant| {
        grant.claimed_at = Some(long_ago);
        grant.last_used_at = Some(long_ago);
    });

    let idle = service.get(&user(PERSON), grant.id).await.unwrap();
    assert_eq!(idle.status, AccountManagerGrantStatus::Expired);

    let renewed = service
        .renew(&user(PERSON), ActorCredential::Session, grant.id, SESSION)
        .await
        .unwrap();
    assert_eq!(renewed.status, AccountManagerGrantStatus::Active);
    assert!(renewed.idle_expires_at.unwrap() > Utc::now() + Duration::days(6));
}

#[tokio::test]
async fn revoked_access_cannot_be_renewed() {
    let (service, _, grant) = active_grant().await;
    service
        .revoke(&user(PERSON), ActorCredential::Session, grant.id)
        .await
        .unwrap();

    let renewed = service
        .renew(&user(PERSON), ActorCredential::Session, grant.id, SESSION)
        .await;

    assert!(matches!(renewed, Err(AccountManagerError::Conflict(_))));
}

#[tokio::test]
async fn renewing_needs_the_persons_session_and_a_shared_team() {
    let (service, repo, grant) = active_grant().await;
    repo.expire(grant.id);

    let by_key = service
        .renew(&user(PERSON), ActorCredential::UserApiKey, grant.id, KEY)
        .await;
    assert!(matches!(
        by_key,
        Err(AccountManagerError::Forbidden(NEEDS_SESSION))
    ));

    repo.part(AGENT, PERSON);
    let parted = service
        .renew(&user(PERSON), ActorCredential::Session, grant.id, SESSION)
        .await;
    assert!(matches!(
        parted,
        Err(AccountManagerError::Forbidden(NOT_TEAMMATES))
    ));
    assert_eq!(repo.status(grant.id), AccountManagerGrantStatus::Active);
}

#[tokio::test]
async fn a_lapsed_unaccepted_legacy_approval_drops_off_the_list() {
    let (service, repo, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    repo.approve_legacy(grant.id);
    repo.expire(grant.id);

    let listed = service.list_managers(&user(PERSON)).await.unwrap();

    assert!(listed.is_empty());
}

#[tokio::test]
async fn a_requester_over_its_hourly_limit_is_refused_without_a_post() {
    let (service, repo, delivery) = service();
    for _ in 0..REQUESTS_PER_WINDOW {
        repo.insert(past_request(
            AGENT,
            PERSON_2,
            AccountManagerGrantStatus::Revoked,
        ));
    }

    let refused = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await;

    assert!(matches!(refused, Err(AccountManagerError::RateLimited(_))));
    assert!(delivery.posts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn requests_older_than_the_window_do_not_count() {
    let (service, repo, _) = service();
    for _ in 0..REQUESTS_PER_WINDOW {
        let mut old = past_request(AGENT, PERSON_2, AccountManagerGrantStatus::Revoked);
        old.created_at = Utc::now() - REQUEST_WINDOW - Duration::minutes(1);
        repo.insert(old);
    }

    service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_target_with_too_many_waiting_requests_is_refused() {
    let (service, repo, _) = service();
    for _ in 0..PENDING_PER_TARGET {
        repo.insert(past_request(
            AGENT_2,
            PERSON,
            AccountManagerGrantStatus::Pending,
        ));
    }

    let refused = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await;

    assert!(matches!(refused, Err(AccountManagerError::RateLimited(_))));
}

#[tokio::test]
async fn asking_again_for_a_pending_request_is_never_limited() {
    let (service, repo, _) = service();
    let first = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    for _ in 0..REQUESTS_PER_WINDOW {
        repo.insert(past_request(
            AGENT,
            PERSON_2,
            AccountManagerGrantStatus::Revoked,
        ));
    }

    let again = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    assert_eq!(again.id, first.id);
}

#[tokio::test]
async fn a_person_asks_to_be_managed_only_from_their_session() {
    let (service, _, delivery) = service();

    let asked = service
        .request(
            &user(PERSON),
            ActorCredential::UserApiKey,
            &user(AGENT),
            AccountManagerRole::Managed,
            None,
            KEY,
        )
        .await;

    assert!(matches!(
        asked,
        Err(AccountManagerError::Forbidden(NEEDS_SESSION))
    ));
    assert!(delivery.posts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_person_approves_only_from_their_session_but_may_decline_from_anywhere() {
    let (service, repo, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    let by_key = service
        .respond(
            &user(PERSON),
            ActorCredential::UserApiKey,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            KEY,
        )
        .await;
    assert!(matches!(
        by_key,
        Err(AccountManagerError::Forbidden(NEEDS_SESSION))
    ));
    assert_eq!(repo.status(grant.id), AccountManagerGrantStatus::Pending);

    let declined = service
        .respond(
            &user(PERSON),
            ActorCredential::UserApiKey,
            grant.id,
            AccountManagerDecision::Decline,
            None,
            KEY,
        )
        .await
        .unwrap();
    assert_eq!(declined.status, AccountManagerGrantStatus::Declined);
}

#[tokio::test]
async fn the_agent_accepts_a_persons_request_with_its_own_key() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(PERSON),
            ActorCredential::Session,
            &user(AGENT),
            AccountManagerRole::Managed,
            None,
            SESSION,
        )
        .await
        .unwrap();

    let accepted = service
        .respond(
            &user(AGENT),
            ActorCredential::UserApiKey,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            KEY,
        )
        .await
        .unwrap();

    // Approval activates the grant; the agent acts by delegation from here.
    assert_eq!(accepted.status, AccountManagerGrantStatus::Active);
}

#[tokio::test]
async fn an_agent_outside_the_persons_team_can_neither_ask_nor_be_asked() {
    let (service, repo, delivery) = service();
    repo.part(AGENT, PERSON);

    let offered = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await;
    let asked = service
        .request(
            &user(PERSON),
            ActorCredential::Session,
            &user(AGENT),
            AccountManagerRole::Managed,
            None,
            SESSION,
        )
        .await;

    assert!(matches!(
        offered,
        Err(AccountManagerError::Forbidden(NOT_TEAMMATES))
    ));
    assert!(matches!(
        asked,
        Err(AccountManagerError::Forbidden(NOT_TEAMMATES))
    ));
    assert!(delivery.posts.lock().unwrap().is_empty());
    assert!(repo.grants.lock().unwrap().is_empty());
}

#[tokio::test]
async fn approval_is_refused_and_the_request_ended_once_the_pair_parts() {
    let (service, repo, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    repo.part(AGENT, PERSON);

    let approved = service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await;

    assert!(matches!(
        approved,
        Err(AccountManagerError::Forbidden(NOT_TEAMMATES))
    ));
    assert_eq!(repo.status(grant.id), AccountManagerGrantStatus::Revoked);
}

#[tokio::test]
async fn accepting_is_refused_and_the_legacy_approval_ended_once_the_pair_parts() {
    let (service, repo, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    repo.approve_legacy(grant.id);
    repo.part(AGENT, PERSON);

    let accepted = service
        .accept(&user(AGENT), ActorCredential::UserApiKey, grant.id)
        .await;

    assert!(matches!(
        accepted,
        Err(AccountManagerError::Forbidden(NOT_TEAMMATES))
    ));
    assert_eq!(repo.status(grant.id), AccountManagerGrantStatus::Revoked);
}

#[tokio::test]
async fn an_active_grant_reads_as_revoked_once_the_pair_parts() {
    let (service, repo, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await
        .unwrap();
    repo.part(AGENT, PERSON);

    let read = service.get(&user(AGENT), grant.id).await.unwrap();
    let managers = service.list_managers(&user(PERSON)).await.unwrap();

    assert_eq!(read.status, AccountManagerGrantStatus::Revoked);
    assert_eq!(repo.status(grant.id), AccountManagerGrantStatus::Revoked);
    assert!(managers.is_empty());
}

#[tokio::test]
async fn reads_show_who_the_manager_is() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    let read = service.get(&user(PERSON), grant.id).await.unwrap();
    let pair = service
        .get_pair(&user(PERSON), &user(AGENT))
        .await
        .unwrap()
        .unwrap();

    for shown in [read, pair] {
        let profile = shown.manager_profile.unwrap();
        assert_eq!(profile.team_name, "Team");
        assert_eq!(profile.created_by_user_id.unwrap().as_ref(), OWNER);
    }
}

fn scopes(list: &[AccountManagerScope]) -> ScopeSet {
    ScopeSet::of(list)
}

use crate::models::AccountManagerScope;

#[tokio::test]
async fn a_request_that_names_no_scopes_asks_for_everything_but_sending_mail() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    assert_eq!(grant.scopes, ScopeSet::DEFAULT_REQUEST);
}

#[tokio::test]
async fn a_request_asks_for_the_scopes_it_names() {
    let (service, _, _) = service();
    let wanted = scopes(&[AccountManagerScope::MailRead, AccountManagerScope::Calendar]);
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            Some(wanted),
            KEY,
        )
        .await
        .unwrap();

    assert_eq!(grant.scopes, wanted);
}

#[tokio::test]
async fn a_request_for_no_scope_is_refused() {
    let (service, _, _) = service();
    let refused = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            Some(ScopeSet::EMPTY),
            KEY,
        )
        .await;

    assert!(matches!(refused, Err(AccountManagerError::BadRequest(_))));
}

#[tokio::test]
async fn asking_again_while_pending_changes_the_request_in_place() {
    let (service, _, delivery) = service();
    let first = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    let wider = ScopeSet::ALL;
    let second = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            Some(wider),
            KEY,
        )
        .await
        .unwrap();
    let unchanged = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();

    assert_eq!(second.id, first.id);
    assert_eq!(second.scopes, wider);
    assert_eq!(unchanged.scopes, wider, "asking with no scopes keeps them");
    assert_eq!(delivery.posts.lock().unwrap().len(), 1, "one card");
}

#[tokio::test]
async fn the_other_side_asking_leaves_a_pending_request_as_made() {
    let (service, _, _) = service();
    let asked = scopes(&[AccountManagerScope::Documents]);
    service
        .request(
            &user(PERSON),
            ActorCredential::Session,
            &user(AGENT),
            AccountManagerRole::Managed,
            Some(asked),
            SESSION,
        )
        .await
        .unwrap();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            Some(ScopeSet::ALL),
            KEY,
        )
        .await
        .unwrap();

    assert_eq!(grant.scopes, asked);
}

#[tokio::test]
async fn the_person_approves_the_scopes_they_choose() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    let chosen = scopes(&[AccountManagerScope::Tasks, AccountManagerScope::MailSend]);
    let approved = service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            Some(chosen),
            SESSION,
        )
        .await
        .unwrap();

    assert_eq!(approved.scopes, chosen);
}

#[tokio::test]
async fn an_approval_with_no_scopes_named_keeps_the_requested_ones() {
    let (service, _, _) = service();
    let asked = scopes(&[AccountManagerScope::Channels]);
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            Some(asked),
            KEY,
        )
        .await
        .unwrap();
    let approved = service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await
        .unwrap();

    assert_eq!(approved.scopes, asked);
}

#[tokio::test]
async fn the_manager_cannot_change_scopes_when_it_approves() {
    let (service, _, _) = service();
    let asked = scopes(&[AccountManagerScope::Documents]);
    let grant = service
        .request(
            &user(PERSON),
            ActorCredential::Session,
            &user(AGENT),
            AccountManagerRole::Managed,
            Some(asked),
            SESSION,
        )
        .await
        .unwrap();
    let wider = service
        .respond(
            &user(AGENT),
            ActorCredential::UserApiKey,
            grant.id,
            AccountManagerDecision::Approve,
            Some(ScopeSet::ALL),
            KEY,
        )
        .await;
    let same = service
        .respond(
            &user(AGENT),
            ActorCredential::UserApiKey,
            grant.id,
            AccountManagerDecision::Approve,
            Some(asked),
            KEY,
        )
        .await
        .unwrap();

    assert!(matches!(wider, Err(AccountManagerError::BadRequest(_))));
    assert_eq!(same.scopes, asked);
}

#[tokio::test]
async fn only_the_person_changes_an_approved_grants_scopes() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await
        .unwrap();
    let narrower = scopes(&[AccountManagerScope::MailRead]);

    let by_agent = service
        .set_scopes(&user(AGENT), grant.id, ScopeSet::ALL, SESSION)
        .await;
    let by_stranger = service
        .set_scopes(&user(PERSON_2), grant.id, narrower, SESSION)
        .await;
    let by_own_key = service
        .set_scopes(&user(PERSON), grant.id, ScopeSet::ALL, KEY)
        .await;
    let empty = service
        .set_scopes(&user(PERSON), grant.id, ScopeSet::EMPTY, SESSION)
        .await;
    let changed = service
        .set_scopes(&user(PERSON), grant.id, narrower, SESSION)
        .await
        .unwrap();
    let widened = service
        .set_scopes(&user(PERSON), grant.id, ScopeSet::ALL, SESSION)
        .await
        .unwrap();

    assert!(matches!(by_agent, Err(AccountManagerError::Forbidden(_))));
    assert!(matches!(by_stranger, Err(AccountManagerError::NotFound)));
    assert!(matches!(
        by_own_key,
        Err(AccountManagerError::Forbidden(NEEDS_SESSION))
    ));
    assert!(matches!(empty, Err(AccountManagerError::BadRequest(_))));
    assert_eq!(changed.scopes, narrower);
    assert_eq!(widened.scopes, ScopeSet::ALL);
}

#[tokio::test]
async fn a_pending_or_ended_grants_scopes_cannot_change() {
    let (service, _, _) = service();
    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(PERSON),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    let narrower = scopes(&[AccountManagerScope::MailRead]);

    let pending = service
        .set_scopes(&user(PERSON), grant.id, narrower, SESSION)
        .await;
    service
        .revoke(&user(PERSON), ActorCredential::Session, grant.id)
        .await
        .unwrap();
    let revoked = service
        .set_scopes(&user(PERSON), grant.id, narrower, SESSION)
        .await;

    assert!(matches!(pending, Err(AccountManagerError::Conflict(_))));
    assert!(matches!(revoked, Err(AccountManagerError::Conflict(_))));
}

// Single-account managers.

/// The agent asks to manage `managed` with its key, and the person approves
/// in their session.
async fn manage(
    service: &TestService,
    manager: &'static str,
    managed: &'static str,
) -> AccountManagerGrant {
    let grant = service
        .request(
            &user(manager),
            ActorCredential::UserApiKey,
            &user(managed),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
        .unwrap();
    service
        .respond(
            &user(managed),
            ActorCredential::Session,
            grant.id,
            AccountManagerDecision::Approve,
            None,
            signs_in(managed),
        )
        .await
        .unwrap()
}

async fn ask(
    service: &TestService,
    manager: &'static str,
    managed: &'static str,
) -> Result<AccountManagerGrant, AccountManagerError> {
    service
        .request(
            &user(manager),
            ActorCredential::UserApiKey,
            &user(managed),
            AccountManagerRole::Manager,
            None,
            KEY,
        )
        .await
}

#[tokio::test]
async fn agents_are_single_account_managers_by_default() {
    let (service, _, _) = service();

    let setting = service
        .account_management(&user(OWNER), &user(AGENT))
        .await
        .unwrap();

    assert!(!setting.multiple_account_management);
    assert_eq!(setting.managed_accounts, 0);
    assert_eq!(setting.managers, 0);
}

#[tokio::test]
async fn a_single_account_manager_cannot_ask_for_a_second_account() {
    let (service, _, delivery) = service();
    manage(&service, AGENT, PERSON).await;
    let posts = delivery.posts.lock().unwrap().len();

    let second = ask(&service, AGENT, PERSON_2).await;

    assert!(matches!(
        second,
        Err(AccountManagerError::Conflict(SINGLE_ACCOUNT_MANAGER))
    ));
    assert_eq!(delivery.posts.lock().unwrap().len(), posts);
}

#[tokio::test]
async fn a_single_account_managers_open_request_holds_its_one_account() {
    let (service, _, _) = service();
    ask(&service, AGENT, PERSON).await.unwrap();

    let offered = ask(&service, AGENT, PERSON_2).await;
    let asked = service
        .request(
            &user(PERSON_2),
            ActorCredential::Session,
            &user(AGENT),
            AccountManagerRole::Managed,
            None,
            SESSION,
        )
        .await;

    assert!(matches!(
        offered,
        Err(AccountManagerError::Conflict(SINGLE_ACCOUNT_MANAGER))
    ));
    assert!(matches!(
        asked,
        Err(AccountManagerError::Conflict(SINGLE_ACCOUNT_MANAGER))
    ));
}

#[tokio::test]
async fn a_single_account_manager_asks_again_for_its_own_account() {
    let (service, _, _) = service();
    let first = manage(&service, AGENT, PERSON).await;

    let again = ask(&service, AGENT, PERSON).await.unwrap();
    let approved = service
        .respond(
            &user(PERSON),
            ActorCredential::Session,
            again.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await
        .unwrap();

    assert_eq!(approved.status, AccountManagerGrantStatus::Active);
    let first = service.get(&user(PERSON), first.id).await.unwrap();
    assert_eq!(first.status, AccountManagerGrantStatus::Revoked);
}

#[tokio::test]
async fn a_single_account_manager_takes_another_account_once_its_grant_ends() {
    let (service, repo, _) = service();
    let first = manage(&service, AGENT, PERSON).await;
    service
        .revoke(&user(PERSON), ActorCredential::Session, first.id)
        .await
        .unwrap();
    // A lapsed request holds nothing either.
    let lapsed = ask(&service, AGENT, PERSON_2).await.unwrap();
    repo.expire(lapsed.id);

    let other = ask(&service, AGENT, PERSON).await;

    assert!(other.is_ok());
}

#[tokio::test]
async fn lapsed_access_still_holds_a_single_account_managers_account() {
    let (service, repo, _) = service();
    let first = manage(&service, AGENT, PERSON).await;
    // Lapsed, the person can still renew it.
    repo.edit(first.id, |grant| {
        grant.expires_at = Some(Utc::now() - Duration::minutes(1));
    });

    let second = ask(&service, AGENT, PERSON_2).await;

    assert!(matches!(
        second,
        Err(AccountManagerError::Conflict(SINGLE_ACCOUNT_MANAGER))
    ));
}

#[tokio::test]
async fn a_single_account_manager_cannot_approve_or_accept_a_second_account() {
    let (service, repo, _) = service();
    manage(&service, AGENT, PERSON).await;
    // Open requests for a second account from before the rule.
    let second = past_request(AGENT, PERSON_2, AccountManagerGrantStatus::Pending);
    let legacy = past_request(AGENT, PERSON_2, AccountManagerGrantStatus::Pending);
    repo.insert(second.clone());
    repo.insert(legacy.clone());
    repo.approve_legacy(legacy.id);

    let approved = service
        .respond(
            &user(PERSON_2),
            ActorCredential::Session,
            second.id,
            AccountManagerDecision::Approve,
            None,
            SESSION,
        )
        .await;
    let accepted = service
        .accept(&user(AGENT), ActorCredential::UserApiKey, legacy.id)
        .await;

    assert!(matches!(
        approved,
        Err(AccountManagerError::Conflict(SINGLE_ACCOUNT_MANAGER))
    ));
    assert!(matches!(
        accepted,
        Err(AccountManagerError::Conflict(SINGLE_ACCOUNT_MANAGER))
    ));
    assert_eq!(repo.status(second.id), AccountManagerGrantStatus::Pending);
}

#[tokio::test]
async fn a_multi_account_manager_manages_several_accounts() {
    let (service, repo, _) = service();
    repo.allow_multiple(AGENT);

    let first = manage(&service, AGENT, PERSON).await;
    let second = manage(&service, AGENT, PERSON_2).await;

    assert_eq!(first.status, AccountManagerGrantStatus::Active);
    assert_eq!(second.status, AccountManagerGrantStatus::Active);
    let setting = service
        .account_management(&user(OWNER), &user(AGENT))
        .await
        .unwrap();
    assert_eq!(setting.managed_accounts, 2);
}

#[tokio::test]
async fn a_single_account_manager_can_manage_a_multi_account_managers_account() {
    let (service, repo, _) = service();
    repo.allow_multiple(AGENT);

    // The managed agent approves with its own key.
    let grant = manage(&service, AGENT_2, AGENT).await;

    assert_eq!(grant.status, AccountManagerGrantStatus::Active);
    assert_eq!(grant.managed_user_id.as_ref(), AGENT);
    // That is the single-account manager's one account.
    assert!(matches!(
        ask(&service, AGENT_2, PERSON).await,
        Err(AccountManagerError::Conflict(SINGLE_ACCOUNT_MANAGER))
    ));
    // And the multi-account manager still manages others while managed.
    assert_eq!(
        manage(&service, AGENT, PERSON).await.status,
        AccountManagerGrantStatus::Active
    );
}

#[tokio::test]
async fn a_multi_account_manager_asks_to_be_managed_with_its_own_key() {
    let (service, repo, _) = service();
    repo.allow_multiple(AGENT);

    let grant = service
        .request(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(AGENT_2),
            AccountManagerRole::Managed,
            None,
            KEY,
        )
        .await
        .unwrap();

    assert_eq!(grant.managed_user_id.as_ref(), AGENT);
    assert_eq!(grant.manager_user_id.as_ref(), AGENT_2);
}

#[tokio::test]
async fn turning_multiple_off_is_refused_while_the_agent_manages_several_accounts() {
    let (service, repo, _) = service();
    repo.allow_multiple(AGENT);
    manage(&service, AGENT, PERSON).await;
    let second = manage(&service, AGENT, PERSON_2).await;

    let refused = service
        .set_multiple_account_management(
            &user(OWNER),
            ActorCredential::Session,
            &user(AGENT),
            false,
        )
        .await;
    let Err(AccountManagerError::InUse(message)) = refused else {
        panic!("expected a refusal, got {refused:?}");
    };
    assert!(message.contains("it manages 2 accounts"), "{message}");
    assert!(message.contains("Revoke"), "{message}");

    service
        .revoke(&user(PERSON_2), ActorCredential::Session, second.id)
        .await
        .unwrap();
    let off = service
        .set_multiple_account_management(
            &user(OWNER),
            ActorCredential::Session,
            &user(AGENT),
            false,
        )
        .await
        .unwrap();
    assert!(!off.multiple_account_management);
    assert_eq!(off.managed_accounts, 1);
}

#[tokio::test]
async fn turning_multiple_off_is_refused_while_the_agent_is_managed() {
    let (service, repo, _) = service();
    repo.allow_multiple(AGENT);
    let grant = manage(&service, AGENT_2, AGENT).await;

    let refused = service
        .set_multiple_account_management(
            &user(OWNER),
            ActorCredential::Session,
            &user(AGENT),
            false,
        )
        .await;
    let Err(AccountManagerError::InUse(message)) = refused else {
        panic!("expected a refusal, got {refused:?}");
    };
    assert!(
        message.contains("an account manager manages its own account"),
        "{message}"
    );

    service
        .revoke(&user(AGENT), ActorCredential::UserApiKey, grant.id)
        .await
        .unwrap();
    assert!(
        service
            .set_multiple_account_management(
                &user(OWNER),
                ActorCredential::Session,
                &user(AGENT),
                false,
            )
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn only_the_owner_or_a_team_admin_changes_the_setting_and_each_change_is_recorded() {
    let (service, repo, _) = service();

    let by_agent = service
        .set_multiple_account_management(
            &user(AGENT),
            ActorCredential::UserApiKey,
            &user(AGENT),
            true,
        )
        .await;
    let by_stranger = service
        .set_multiple_account_management(
            &user(PERSON),
            ActorCredential::Session,
            &user(AGENT),
            true,
        )
        .await;
    assert!(matches!(
        by_agent,
        Err(AccountManagerError::Forbidden(NOT_CONFIGURER))
    ));
    assert!(matches!(by_stranger, Err(AccountManagerError::NotFound)));
    // The agent reads its own setting; a stranger can't.
    assert!(
        service
            .account_management(&user(AGENT), &user(AGENT))
            .await
            .is_ok()
    );
    assert!(matches!(
        service
            .account_management(&user(PERSON), &user(AGENT))
            .await,
        Err(AccountManagerError::NotFound)
    ));

    for enabled in [true, true, false] {
        service
            .set_multiple_account_management(
                &user(OWNER),
                ActorCredential::Session,
                &user(AGENT),
                enabled,
            )
            .await
            .unwrap();
    }

    assert_eq!(
        repo.setting_events.lock().unwrap().as_slice(),
        [
            (AGENT.to_string(), true, OWNER.to_string()),
            (AGENT.to_string(), false, OWNER.to_string()),
        ]
    );
}

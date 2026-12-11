//! Hand-written fakes of what [`AuthRpc`] calls, and an [`AuthRpc`] over
//! them and a FusionAuth client.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use ai_billing_core::{BillingError, BillingPeriod, SubscriptionScope};
use authentication_service_rpc::api::{AgentEnrollment, ComputerId, EnrollmentGeneration};
use authentication_service_rpc::{ErrorCode, ErrorResponse, TeamAgentOperations};
use fusionauth::FusionAuthClient;
use github_core::models::{GithubAccessToken, GithubError, GithubLinkToken};
use macro_user_id::lowercased::Lowercase;
use macro_user_id::user_id::{MacroUserId, MacroUserIdStr};
use upstream_error::{UpstreamError, UpstreamFailure};
use uuid::Uuid;

use super::{AuthRpc, GithubAccounts, Settlement, SubscriptionPeriods};
use crate::domain::microsoft::{
    CompletedMicrosoftGrant, LinkStart, MicrosoftAccessGrant, MicrosoftAuth, MicrosoftAuthError,
};

pub(crate) const LINKED_USER: &str = "macro|ada@example.com";
pub(crate) const STALE_USER: &str = "macro|stale@example.com";
pub(crate) const GITHUB_DOWN_USER: &str = "macro|github-down@example.com";
pub(crate) const BROKEN_USER: &str = "macro|broken@example.com";

pub(crate) fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).unwrap()
}

fn github_outage() -> GithubError {
    GithubError::Upstream(UpstreamError {
        service: "GitHub",
        failure: UpstreamFailure::Unavailable,
    })
}

/// The id of every link [`FakeGithub`] answers.
pub(crate) const GITHUB_LINK: Uuid = Uuid::from_u128(0x0195f1a2_0000_7000_8000_000000000003);

/// GitHub links by user: [`LINKED_USER`] is linked, [`STALE_USER`] must
/// link again, [`GITHUB_DOWN_USER`] meets a GitHub outage,
/// [`BROKEN_USER`] an internal failure, anyone else never linked.
#[derive(Default)]
pub(crate) struct FakeGithub {
    pub(crate) deleted: Mutex<Vec<(String, Uuid)>>,
}

impl GithubAccounts for FakeGithub {
    async fn user_link_token(
        &self,
        user: &MacroUserId<Lowercase<'static>>,
    ) -> Result<GithubLinkToken, GithubError> {
        match user.as_ref() {
            LINKED_USER => Ok(GithubLinkToken::Linked {
                link_id: GITHUB_LINK,
                token: GithubAccessToken::new("gho".to_owned()),
            }),
            STALE_USER => Ok(GithubLinkToken::ReauthenticationRequired {
                link_id: GITHUB_LINK,
            }),
            GITHUB_DOWN_USER => Err(github_outage()),
            BROKEN_USER => Err(GithubError::Internal(anyhow::anyhow!("boom"))),
            _ => Ok(GithubLinkToken::NotLinked),
        }
    }

    async fn delete_user_github_link(
        &self,
        user: &MacroUserId<Lowercase<'static>>,
        link_id: Uuid,
    ) -> Result<(), GithubError> {
        match user.as_ref() {
            GITHUB_DOWN_USER => Err(github_outage()),
            BROKEN_USER => Err(GithubError::Internal(anyhow::anyhow!("boom"))),
            user => {
                self.deleted
                    .lock()
                    .unwrap()
                    .push((user.to_owned(), link_id));
                Ok(())
            }
        }
    }
}

/// Settles everyone, answering `error` when one is set.
#[derive(Default)]
pub(crate) struct FakeBilling {
    pub(crate) error: Mutex<Option<BillingError>>,
    pub(crate) settled: Mutex<Vec<String>>,
}

impl Settlement for FakeBilling {
    async fn settle_payer(&self, user: &MacroUserIdStr<'_>) -> Result<(), BillingError> {
        self.settled.lock().unwrap().push(user.to_string());
        match self.error.lock().unwrap().take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

/// A personal period for customer `cus_1`; teams have none; customer
/// `cus_broken` fails.
#[derive(Default)]
pub(crate) struct FakePayments {
    pub(crate) asked: Mutex<Vec<(String, SubscriptionScope)>>,
}

pub(crate) fn period() -> BillingPeriod {
    BillingPeriod {
        start: "2026-11-01T00:00:00Z".parse().unwrap(),
        end: "2026-12-01T00:00:00Z".parse().unwrap(),
    }
}

impl SubscriptionPeriods for FakePayments {
    async fn current_period(
        &self,
        customer_id: &str,
        scope: SubscriptionScope,
    ) -> Result<Option<BillingPeriod>, BillingError> {
        self.asked
            .lock()
            .unwrap()
            .push((customer_id.to_owned(), scope));
        match (customer_id, scope) {
            ("cus_broken", _) => Err(BillingError::Payment(anyhow::anyhow!("stripe down"))),
            (_, SubscriptionScope::Personal) => Ok(Some(period())),
            (_, SubscriptionScope::Team { .. }) => Ok(None),
        }
    }
}

/// Outlook grants answered by generation: 0 is gone, 1 lacks
/// permissions, 2 meets a Microsoft outage, anything else is granted.
/// Grant attempts complete only for [`GRANT_OWNER`].
#[derive(Default)]
pub(crate) struct FakeMicrosoft {
    pub(crate) revoked: Mutex<Vec<(Uuid, i64, String)>>,
}

pub(crate) const GRANT_OWNER: Uuid = Uuid::from_u128(0x0195f1a2_0000_7000_8000_000000000002);

fn by_generation(
    generation: i64,
    cached: bool,
) -> Result<MicrosoftAccessGrant, MicrosoftAuthError> {
    match generation {
        0 => Err(MicrosoftAuthError::ReauthorizationRequired),
        1 => Err(MicrosoftAuthError::MissingPermissions),
        2 => Err(MicrosoftAuthError::Unavailable),
        _ => Ok(MicrosoftAccessGrant::for_test(
            "eyJ0",
            vec!["Mail.ReadWrite".to_owned()],
            cached,
        )),
    }
}

pub(crate) fn completed_grant(attempt: Uuid) -> CompletedMicrosoftGrant {
    CompletedMicrosoftGrant {
        calendar_requested: true,
        grant_id: attempt,
        generation: 3,
        owner: GRANT_OWNER,
        email: "ada@example.com".to_owned(),
        tenant_id: "tenant".to_owned(),
        mailbox_id: "mailbox".to_owned(),
        scopes: vec!["Mail.ReadWrite".to_owned()],
    }
}

#[async_trait::async_trait]
impl MicrosoftAuth for FakeMicrosoft {
    async fn new_connections_enabled(&self, _user: &MacroUserIdStr<'_>) -> bool {
        false
    }

    fn admin_consent_url(
        &self,
        _redirect_uri: &str,
        _return_uri: &str,
        _calendar: bool,
    ) -> Result<String, MicrosoftAuthError> {
        Err(MicrosoftAuthError::NotConfigured)
    }

    async fn revoke_released_grant(
        &self,
        id: Uuid,
        generation: i64,
        owner: &str,
    ) -> Result<(), MicrosoftAuthError> {
        if generation == 2 {
            return Err(MicrosoftAuthError::Unavailable);
        }
        self.revoked
            .lock()
            .unwrap()
            .push((id, generation, owner.to_owned()));
        Ok(())
    }

    async fn completed_grant(
        &self,
        attempt: Uuid,
        owner: Uuid,
    ) -> Result<CompletedMicrosoftGrant, MicrosoftAuthError> {
        if owner != GRANT_OWNER {
            return Err(MicrosoftAuthError::InvalidAttempt);
        }
        if attempt.is_nil() {
            return Err(MicrosoftAuthError::Busy);
        }
        Ok(completed_grant(attempt))
    }

    async fn start_link(
        &self,
        _owner: Uuid,
        _user: &MacroUserIdStr<'_>,
        _redirect_uri: String,
        _return_uri: Option<String>,
        _calendar_requested: bool,
        _reconnect: Option<Uuid>,
    ) -> Result<LinkStart, MicrosoftAuthError> {
        Err(MicrosoftAuthError::NotConfigured)
    }

    async fn complete_link(
        &self,
        _id: Uuid,
        _identity_provider_id: &str,
        _code: &str,
    ) -> Result<crate::domain::microsoft::CompletedLink, MicrosoftAuthError> {
        Err(MicrosoftAuthError::NotConfigured)
    }

    async fn disconnect_token(
        &self,
        _link_id: Uuid,
        generation: i64,
        _sync_generation: i64,
    ) -> Result<MicrosoftAccessGrant, MicrosoftAuthError> {
        by_generation(generation, false)
    }

    async fn access_token(
        &self,
        _link_id: Uuid,
        generation: i64,
        _sync_generation: i64,
        force_refresh: bool,
    ) -> Result<MicrosoftAccessGrant, MicrosoftAuthError> {
        by_generation(generation, !force_refresh)
    }
}

/// Fake `TeamAgentOperations` for over-the-wire tests.
#[derive(Default)]
pub(crate) struct FakeTeamAgents {
    pub(crate) removals: Mutex<Vec<(Uuid, String)>>,
}

impl TeamAgentOperations for FakeTeamAgents {
    type Error = ErrorResponse;

    async fn finish_agent_removal(
        &self,
        team_id: Uuid,
        agent: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        if team_id.is_nil() {
            return Err(ErrorResponse::new(
                ErrorCode::ComputerBusy,
                "agent computer busy",
            ));
        }
        self.removals
            .lock()
            .unwrap()
            .push((team_id, agent.to_string()));
        Ok(())
    }

    async fn issue_agent_enrollment(
        &self,
        _computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, ErrorResponse> {
        if generation.get() == 0 {
            return Ok(None);
        }
        let mut env = BTreeMap::new();
        env.insert("MACRO_API_KEY".to_owned(), "secret-key".to_owned());
        Ok(Some(AgentEnrollment::new(user(LINKED_USER), env)))
    }

    async fn redeliver_agent_enrollment(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, ErrorResponse> {
        self.issue_agent_enrollment(computer, generation).await
    }
}

/// The fakes behind one [`AuthRpc`], for assertions on what it asked.
pub(crate) struct Fakes {
    pub(crate) github: Arc<FakeGithub>,
    pub(crate) billing: Arc<FakeBilling>,
    pub(crate) payments: Arc<FakePayments>,
    pub(crate) microsoft: Arc<FakeMicrosoft>,
    pub(crate) team_agents: Arc<FakeTeamAgents>,
}

pub(crate) type FakeRpc = AuthRpc<FakeGithub, FakeBilling, FakePayments>;

/// An [`AuthRpc`] over `auth_client` and fresh fakes; Outlook is configured
/// unless `microsoft` is false.
pub(crate) fn rpc(auth_client: FusionAuthClient, microsoft: bool) -> (FakeRpc, Fakes) {
    let fakes = Fakes {
        github: Arc::default(),
        billing: Arc::default(),
        payments: Arc::default(),
        microsoft: Arc::default(),
        team_agents: Arc::default(),
    };
    let microsoft_auth: Option<Arc<dyn MicrosoftAuth>> =
        microsoft.then(|| Arc::clone(&fakes.microsoft) as Arc<dyn MicrosoftAuth>);
    let rpc = AuthRpc {
        auth_client: Arc::new(auth_client),
        microsoft_auth,
        github: Arc::clone(&fakes.github),
        billing: Arc::clone(&fakes.billing),
        payments: Arc::clone(&fakes.payments),
        relocations: super::account_links::InboxGrantRelocations::default(),
    };
    (rpc, fakes)
}

/// A FusionAuth client nobody answers, for calls that never reach it.
pub(crate) fn unreachable_fusionauth() -> FusionAuthClient {
    FusionAuthClient::new(
        "api-key".into(),
        "application-id".into(),
        "client-secret".into(),
        "http://127.0.0.1:9".into(),
        "http://localhost/callback".into(),
        "google-client-id".into(),
        "google-client-secret".into(),
    )
}

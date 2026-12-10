//! A stand-in for Macro's authentication service's internal API
//! (`authentication_service_rpc`): Microsoft access tokens for the links
//! bound with [`OutlookEmulator::link_mailbox`], the grants of finished
//! Microsoft sign-ins, and revoking them. Google access tokens come from a
//! [`GoogleTokenSource`] the caller gives, since a stack runs both
//! providers behind the one authentication service address.
//!
//! [`OutlookEmulator::authentication_rpc_server`] builds the gRPC server;
//! the caller serves it over CA-signed mTLS (`RpcServer::serve_tls` with
//! `macro_rpc::tls::server_config`), with leaves of an [`authority`] CA, so
//! each call is authorized by its caller's identity as the real service's
//! are. Every call is in the request log on route
//! `oauth.token`, with the mailbox it is for, and faults on that route
//! apply to Microsoft tokens.

use std::future::Future;
use std::sync::Arc;

use authentication_service_rpc::api::{
    AgentEnrollment, CompletedMicrosoftGrant, ComputerId, EnrollmentGeneration, FusionAuthUserId,
    GithubLink, GoogleAccessToken, IdentityProviderName, InboxGrantRelocation, LinkedEmail,
    MacroUserIdStr, MicrosoftAccessToken, MicrosoftGrantBinding, ReleasedMicrosoftGrant,
    StripeCustomerId, SubscriptionPeriod, SubscriptionScope,
};
use authentication_service_rpc::{AccountLinks, AiBilling, ProviderTokens, TeamAgentOperations};
use macro_rpc::server::{RpcServer, ServerBuilder, ServerError, ServerSettings};
use uuid::Uuid;

pub use authentication_service_rpc::{ErrorCode, ErrorResponse};

use crate::fault::Route;
use crate::mailbox::SEEDED_SCOPES as SCOPES;
use crate::state::State;
use crate::{OutlookEmulator, RequestRecord};

pub mod authority;

/// Where the stand-in gets Google access tokens: the Gmail emulator, in a
/// stack that runs both providers.
pub trait GoogleTokenSource: Send + Sync + 'static {
    /// The access token of `fusionauth_user_id`'s linked Google account
    /// `email`, or the authentication service's error for it.
    fn google_access_token(
        &self,
        fusionauth_user_id: &str,
        email: &str,
    ) -> impl Future<Output = Result<String, ErrorResponse>> + Send;
}

/// The authentication service's internal API, as the emulator answers it.
pub struct AuthenticationStandIn<Google> {
    emulator: OutlookEmulator,
    google: Google,
}

impl<Google: GoogleTokenSource> AuthenticationStandIn<Google> {
    /// The stand-in for `emulator`, getting Google tokens from `google`.
    pub fn new(emulator: OutlookEmulator, google: Google) -> Self {
        Self { emulator, google }
    }
}

impl OutlookEmulator {
    /// A gRPC server of the authentication service's internal API, answered
    /// by [`AuthenticationStandIn`]. Serve it with `RpcServer::serve_tls`
    /// and a leaf of [`authority::STAND_IN_IDENTITY`], and point services
    /// at it with `OVERRIDE_AUTH_SERVICE_RPC_URL`.
    pub async fn authentication_rpc_server<Google: GoogleTokenSource>(
        &self,
        google: Google,
    ) -> Result<RpcServer, ServerError> {
        let stand_in = Arc::new(AuthenticationStandIn::new(self.clone(), google));
        authentication_service_rpc::server::add_services(
            ServerBuilder::new(ServerSettings::default()),
            stand_in.clone(),
            stand_in.clone(),
            stand_in.clone(),
            stand_in,
        )
        .build()
        .await
    }
}

/// The HTTP status the authentication service answered a code with, for
/// the request log.
fn status(code: ErrorCode) -> u16 {
    match code {
        ErrorCode::ReauthorizationRequired => 401,
        ErrorCode::Forbidden => 403,
        ErrorCode::NotFound => 404,
        ErrorCode::Conflict | ErrorCode::ComputerBusy => 409,
        ErrorCode::InvalidRequest => 400,
        ErrorCode::Unavailable => 503,
        ErrorCode::Internal => 500,
    }
}

/// The code the authentication service answers a Microsoft error status
/// with.
fn code(status: u16) -> ErrorCode {
    match status {
        400 => ErrorCode::InvalidRequest,
        401 => ErrorCode::ReauthorizationRequired,
        403 => ErrorCode::Forbidden,
        404 => ErrorCode::NotFound,
        409 => ErrorCode::Conflict,
        429 | 502..=504 => ErrorCode::Unavailable,
        _ => ErrorCode::Internal,
    }
}

/// An injected `oauth.token` fault for `mailbox`, as the error the
/// authentication service passes on.
fn fault(state: &mut State, mailbox: &str) -> Option<ErrorResponse> {
    let fault = state.take_fault(Some(mailbox), Route::OauthToken, None, false)?;
    let error = fault.error?.graph_error(fault.retry_after_seconds);
    Some(ErrorResponse::new(code(error.status), error.message))
}

/// Records a call in the request log: `path` names the RPC and its
/// arguments, as the HTTP route's path and query did.
fn record<Answer>(
    state: &mut State,
    path: String,
    mailbox: Option<String>,
    answered: &Result<Answer, ErrorResponse>,
) {
    let at = state.now();
    state.requests.push(RequestRecord {
        at,
        method: "POST".to_owned(),
        path,
        route: Some(Route::OauthToken),
        mailbox,
        status: answered
            .as_ref()
            .map_or_else(|error| status(error.code), |_| 200),
    });
}

/// The id the stand-in gives the grant one principal holds for a mailbox.
/// Like the authentication service, each principal who signs in to a mailbox
/// holds a grant of their own.
fn grant_id(owner: &str, email: &str) -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, format!("{owner}\n{email}").as_bytes())
}

fn not_served(what: &str) -> ErrorResponse {
    ErrorResponse::new(
        ErrorCode::NotFound,
        format!("the authentication service stand-in does not serve {what}"),
    )
}

impl OutlookEmulator {
    /// What the authentication service answers for a link's token: the
    /// access token with its scopes and whether it came from the cache,
    /// `NotFound` for a link it does not know, and `ReauthorizationRequired`
    /// for a grant Microsoft no longer honours. Faults on `oauth.token`
    /// apply.
    fn link_token(
        &self,
        rpc: &str,
        binding: MicrosoftGrantBinding,
        force_refresh: bool,
    ) -> Result<(String, bool), ErrorResponse> {
        let link_id = binding.link_id.to_string();
        let path = format!("/{rpc}?link_id={link_id}&force_refresh={force_refresh}");
        self.with_state(|state| {
            let email = state.links.get(&link_id).cloned();
            let answered = match &email {
                None => Err(ErrorResponse::new(ErrorCode::NotFound, "unknown link")),
                Some(email) => match fault(state, email) {
                    Some(error) => Err(error),
                    None => state
                        .link_access_token(&link_id, force_refresh)
                        .map_err(|error| {
                            ErrorResponse::new(
                                ErrorCode::ReauthorizationRequired,
                                error.to_string(),
                            )
                        }),
                },
            };
            record(state, path, email, &answered);
            answered
        })
    }
}

impl<Google: GoogleTokenSource> ProviderTokens for AuthenticationStandIn<Google> {
    type Error = ErrorResponse;

    async fn google_access_token(
        &self,
        fusionauth_user_id: FusionAuthUserId,
        email: LinkedEmail,
    ) -> Result<GoogleAccessToken, ErrorResponse> {
        let access_token = self
            .google
            .google_access_token(fusionauth_user_id.as_str(), email.as_str())
            .await?;
        Ok(GoogleAccessToken { access_token })
    }

    async fn microsoft_access_token(
        &self,
        binding: MicrosoftGrantBinding,
        force_refresh: bool,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        let (access_token, cached) =
            self.emulator
                .link_token("GetMicrosoftAccessToken", binding, force_refresh)?;
        Ok(MicrosoftAccessToken {
            access_token,
            scopes: SCOPES.iter().map(|scope| (*scope).to_owned()).collect(),
            cached: Some(cached),
        })
    }

    async fn microsoft_disconnect_token(
        &self,
        binding: MicrosoftGrantBinding,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        let (access_token, _) =
            self.emulator
                .link_token("GetMicrosoftDisconnectToken", binding, false)?;
        Ok(MicrosoftAccessToken {
            access_token,
            scopes: SCOPES.iter().map(|scope| (*scope).to_owned()).collect(),
            cached: None,
        })
    }

    async fn github_link(
        &self,
        _user: MacroUserIdStr<'static>,
    ) -> Result<GithubLink, ErrorResponse> {
        Err(not_served("GitHub links"))
    }
}

impl<Google: GoogleTokenSource> AccountLinks for AuthenticationStandIn<Google> {
    type Error = ErrorResponse;

    async fn remove_link(
        &self,
        _fusionauth_user_id: FusionAuthUserId,
        _linked_email: LinkedEmail,
        _provider: IdentityProviderName,
    ) -> Result<(), ErrorResponse> {
        Err(not_served("removing links"))
    }

    async fn delete_github_link(
        &self,
        _user: MacroUserIdStr<'static>,
        _link_id: Uuid,
    ) -> Result<(), ErrorResponse> {
        Err(not_served("GitHub links"))
    }

    /// The grant a finished Microsoft sign-in produced. The attempt is one
    /// bound to a mailbox with `link_mailbox`; the owner is whoever asks. A
    /// grant described after the last one was released is a new sign-in:
    /// the mailbox gets tokens again, as after a consent.
    async fn completed_microsoft_grant(
        &self,
        attempt_id: Uuid,
        owner: Uuid,
    ) -> Result<CompletedMicrosoftGrant, ErrorResponse> {
        let attempt = attempt_id.to_string();
        let path = format!("/GetCompletedMicrosoftGrant?attempt_id={attempt}&owner={owner}");
        self.emulator.with_state(|state| {
            let email = state.links.get(&attempt).cloned();
            let answered = (|| {
                let unknown = || ErrorResponse::new(ErrorCode::NotFound, "unknown attempt");
                let email = email.as_deref().ok_or_else(unknown)?;
                state.reinstate(email).map_err(|_| unknown())?;
                let mailbox = state.mailboxes.get(email).ok_or_else(unknown)?;
                let (email, tenant_id, mailbox_id) = (
                    mailbox.email.clone(),
                    mailbox.tenant_id.clone(),
                    mailbox.user_id.clone(),
                );
                let id = grant_id(&owner.to_string(), &email);
                state.grants.insert(id, email.clone());
                state
                    .link_grants
                    .entry(attempt.clone())
                    .or_default()
                    .insert(id);
                Ok(CompletedMicrosoftGrant {
                    calendar_requested: false,
                    grant_id: id,
                    generation: 1,
                    owner,
                    email,
                    tenant_id,
                    mailbox_id,
                    scopes: SCOPES.iter().map(|scope| (*scope).to_owned()).collect(),
                })
            })();
            record(state, path, email, &answered);
            answered
        })
    }

    /// Releases the grant it names; the grants other principals hold for
    /// the same mailbox stay. A link described with only released grants
    /// gets no more access tokens, and the mailbox is revoked once no grant
    /// for it is left.
    async fn revoke_microsoft_grant(
        &self,
        grant: ReleasedMicrosoftGrant,
    ) -> Result<(), ErrorResponse> {
        let path = format!("/RevokeMicrosoftGrant?grant_id={}", grant.grant_id);
        self.emulator.with_state(|state| {
            let email = state.grants.remove(&grant.grant_id);
            if let Some(email) = &email
                && !state.grants.values().any(|held| held == email)
            {
                // A mailbox already gone has nothing left to revoke.
                state.revoke_grant(email).ok();
            }
            let answered = Ok(());
            record(state, path, email, &answered);
            answered
        })
    }

    async fn relocate_inbox_grant(
        &self,
        _relocation: InboxGrantRelocation,
    ) -> Result<FusionAuthUserId, ErrorResponse> {
        Err(not_served("shared Gmail inboxes"))
    }

    async fn delete_inbox_grant_user(
        &self,
        _fusionauth_user_id: FusionAuthUserId,
    ) -> Result<(), ErrorResponse> {
        Err(not_served("shared Gmail inboxes"))
    }
}

impl<Google: GoogleTokenSource> AiBilling for AuthenticationStandIn<Google> {
    type Error = ErrorResponse;

    async fn settle(&self, _user: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        Err(not_served("billing"))
    }

    async fn subscription_period(
        &self,
        _customer: StripeCustomerId,
        _scope: SubscriptionScope,
    ) -> Result<Option<SubscriptionPeriod>, ErrorResponse> {
        Err(not_served("billing"))
    }
}

impl<Google: GoogleTokenSource> TeamAgentOperations for AuthenticationStandIn<Google> {
    type Error = ErrorResponse;

    async fn finish_agent_removal(
        &self,
        _team_id: Uuid,
        _agent: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        Err(not_served("team agent operations"))
    }

    async fn issue_agent_enrollment(
        &self,
        _computer: ComputerId,
        _generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, ErrorResponse> {
        Err(not_served("team agent operations"))
    }

    async fn redeliver_agent_enrollment(
        &self,
        _computer: ComputerId,
        _generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, ErrorResponse> {
        Err(not_served("team agent operations"))
    }
}

//! Connect sessions: creating one, and ending one that failed.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration, Utc};
use rand::RngCore as _;
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::domain::{
    Customers,
    funnel::{FunnelEvent, FunnelStep, attempt_id},
};
use connect_core::domain::{Error, models::validate_origin};

use super::{
    OAuthService,
    clients::registration_name,
    models::{CreatedSession, Session},
    ports::OAuthRepository,
    urls::return_url,
};
use crate::domain::trace::current_traceparent;

pub(super) const SESSION_LIFETIME: Duration = Duration::minutes(10);

/// Replaces the customer's allowed redirect origins: at least one, each a
/// valid origin. Whether the customer exists.
pub async fn set_redirect_origins(
    repository: &dyn OAuthRepository,
    customer_id: Uuid,
    origins: &[String],
) -> Result<bool, Error> {
    if origins.is_empty() {
        return Err(Error::InvalidRequest("redirect_origin_required"));
    }
    for origin in origins {
        validate_origin(origin)?;
    }
    repository.set_redirect_origins(customer_id, origins).await
}

impl OAuthService {
    /// Creates a connect session for `user_id`, and counts the user as
    /// active this month. A count that fails is logged, never the session's
    /// failure.
    pub async fn start_session(
        &self,
        customers: &dyn Customers,
        customer_id: Uuid,
        user_id: String,
        app_id: String,
        redirect_url: Option<String>,
    ) -> Result<CreatedSession, Error> {
        let session = self
            .create_session(customer_id, user_id.clone(), app_id, redirect_url)
            .await?;
        if let Err(error) = customers.record_active_user(customer_id, &user_id).await {
            tracing::warn!(%error, %customer_id, "active user was not recorded");
        }
        Ok(session)
    }

    /// A connect session for `user_id` and `app_id`, ending at
    /// `redirect_url` (an allowed origin) or Connect's own page.
    #[tracing::instrument(name = "connect.session.create", skip_all, fields(customer_id = %customer_id, app_id = %connect_core::domain::models::log_app_id(&app_id), registration_kind, connect_attempt, outcome), err)]
    pub async fn create_session(
        &self,
        customer_id: Uuid,
        user_id: String,
        app_id: String,
        redirect_url: Option<String>,
    ) -> Result<CreatedSession, Error> {
        let result = self
            .create_session_inner(customer_id, user_id, app_id, redirect_url)
            .await;
        // Recorded once, here: tracing's log output appends every record of
        // a field, so a placeholder outcome would print beside the real one.
        tracing::Span::current().record(
            "outcome",
            match &result {
                Ok(_) => "created",
                Err(Error::InvalidRequest("redirect_origin_not_allowed")) => "redirect_denied",
                Err(_) => "error",
            },
        );
        result
    }

    async fn create_session_inner(
        &self,
        customer_id: Uuid,
        user_id: String,
        app_id: String,
        redirect_url: Option<String>,
    ) -> Result<CreatedSession, Error> {
        let app = self.app(&app_id)?;
        self.require_customer_client(customer_id, app).await?;
        tracing::Span::current().record(
            "registration_kind",
            registration_name(app.client_registration),
        );
        // Postgres text refuses NUL, so it is refused here, as bad input.
        if user_id.is_empty() || user_id.len() > 1024 || user_id.contains('\0') {
            return Err(Error::InvalidRequest("invalid_external_user_id"));
        }
        // No redirect: the user lands on Connect's own page, which needs no
        // allowlist entry because it is not the customer's to choose.
        let own_page = redirect_url.is_none();
        let redirect_url = redirect_url.unwrap_or_else(|| self.route_url("/connected"));
        if redirect_url.contains('\0') {
            return Err(Error::InvalidRequest("invalid_redirect_url"));
        }
        let redirect =
            Url::parse(&redirect_url).map_err(|_| Error::InvalidRequest("invalid_redirect_url"))?;
        if !redirect.username().is_empty()
            || redirect.password().is_some()
            || redirect
                .query_pairs()
                .any(|(name, _)| matches!(name.as_ref(), "status" | "app_id" | "reason"))
        {
            return Err(Error::InvalidRequest("invalid_redirect_url"));
        }
        let origin = redirect.origin().ascii_serialization();
        let allowed = self.repository.allowed_origins(customer_id).await?;
        if !own_page && !allowed.iter().any(|entry| entry == &origin) {
            return Err(Error::InvalidRequest("redirect_origin_not_allowed"));
        }
        let mut token_bytes = Zeroizing::new([0_u8; 32]);
        rand::rng().fill_bytes(&mut *token_bytes);
        let session = Session {
            token: URL_SAFE_NO_PAD.encode(*token_bytes),
            customer_id,
            user_id,
            app_id,
            redirect_url,
            expires_at: Utc::now() + SESSION_LIFETIME,
            traceparent: current_traceparent(),
            tenant: None,
        };
        self.repository.create_session(&session).await?;
        let attempt = attempt_id(&session.token);
        tracing::Span::current().record("connect_attempt", attempt.as_str());
        self.funnel(FunnelEvent {
            attempt: &attempt,
            customer_id: session.customer_id,
            user_id: &session.user_id,
            app_id: &session.app_id,
            step: FunnelStep::Started,
            detail: None,
            workspace_id: None,
            connection_id: None,
        })
        .await;
        Ok(CreatedSession {
            connect_url: self.route_url(&format!("/v1/connect/{}", session.token)),
            expires_at: session.expires_at,
        })
    }

    /// Where to send a user whose connect failed before the vendor's page:
    /// back to the customer with `status=error` and a reason, so their UI
    /// stops waiting. `InvalidState` when the session is gone or expired.
    pub async fn connect_failed(&self, token: &str, reason: &str) -> Result<String, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        self.funnel(FunnelEvent {
            attempt: &attempt_id(&session.token),
            customer_id: session.customer_id,
            user_id: &session.user_id,
            app_id: &session.app_id,
            step: FunnelStep::Failed,
            detail: Some(reason),
            workspace_id: None,
            connection_id: None,
        })
        .await;
        return_url(&session.redirect_url, &session.app_id, Some(reason))
    }
}

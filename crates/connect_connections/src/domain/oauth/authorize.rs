//! Sending the user to the vendor: the OAuth client, the state and the
//! authorization URL.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::Utc;
use connect_registry::{ApiOAuth, App, Byo, ClientRegistration};
use rand::RngCore as _;
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

use tracing::Instrument as _;

use crate::domain::funnel::{FunnelStep, attempt_id};
use connect_core::domain::{Error, Grant};

use super::{
    OAuthService,
    clients::registration_name,
    contexts::{client_context, state_context},
    grants::API_ISSUER,
    models::{Client, OAuthClientRecord, OAuthState, Session},
    session::SESSION_LIFETIME,
    setup::byo,
};
use crate::domain::trace::{continue_trace, current_traceparent, log_error};

/// RFC 9207: a callback naming its issuer must name the flow's, or it is a
/// mix-up across vendors sharing the one callback. An API leg's issuer is
/// Connect's own label, with nothing to compare against.
pub(super) fn same_issuer(callback: &str, flow: &str) -> bool {
    flow == API_ISSUER || callback.trim_end_matches('/') == flow.trim_end_matches('/')
}

impl OAuthService {
    /// The vendor's authorization URL for this connect session. Its span
    /// continues the session's trace: the session is read first, so the span
    /// is parented before it starts.
    pub async fn authorize(&self, token: &str) -> Result<String, Error> {
        let session = self.repository.get_session(token).await;
        let span = tracing::info_span!(
            "connect.authorize",
            app_id = tracing::field::Empty,
            registration_kind = tracing::field::Empty,
            connect_attempt = %attempt_id(token),
            outcome = tracing::field::Empty,
        );
        if let Ok(Some(session)) = &session {
            continue_trace(&span, session.traceparent.as_deref());
        }
        let result = self.authorize_inner(session).instrument(span.clone()).await;
        // Recorded once, here: tracing's log output appends every record of
        // a field, so a placeholder outcome would print beside the real one.
        span.record(
            "outcome",
            if result.is_ok() {
                "redirected"
            } else {
                "error"
            },
        );
        log_error(&span, &result);
        result
    }

    async fn authorize_inner(
        &self,
        session: Result<Option<Session>, Error>,
    ) -> Result<String, Error> {
        let traceparent = current_traceparent();
        let session = session?.ok_or(Error::InvalidState)?;
        tracing::Span::current().record("app_id", session.app_id.as_str());
        let app = self.app(&session.app_id)?;
        self.require_customer_client(session.customer_id, app)
            .await?;
        // The key comes first: a consent without one would leave a connection
        // whose token export can only answer needs_reauth.
        if app.api_key.is_some()
            && self
                .repository
                .api_key_setup(&session.token)
                .await?
                .is_none()
        {
            return Err(Error::InvalidRequest("api_key_required"));
        }
        if let Some(api) = app.api.as_ref().filter(|api| api.serves_mcp) {
            return self
                .api_authorize(
                    app,
                    api,
                    session.customer_id,
                    session.user_id,
                    session.app_id,
                    session.redirect_url,
                    traceparent,
                    Some(session.token),
                )
                .await;
        }
        let own = match &session.tenant {
            Some(tenant) => self
                .attempt_tenant_client(app, session.customer_id, tenant, Some(&session.token), None)
                .await?
                .map(|record| (tenant, record)),
            None => None,
        };
        if byo(app).is_some()
            && own.is_none()
            && app.client_registration == ClientRegistration::OwnApp
            && self.repository.self_serve(session.customer_id).await?
        {
            return Err(Error::Conflict("own_client_required"));
        }
        if own.is_none() && byo(app) == Some(Byo::Required) {
            return Err(Error::InvalidRequest("tenant_client_required"));
        }
        let server_url = if let Some((_, record)) = &own {
            record.mcp_url.clone()
        } else if let Some(tenant) = &session.tenant {
            app.mcp_url_for(Some(tenant))
        } else {
            self.server_url(app, session.customer_id, &session.user_id, None)
                .await?
        };
        let metadata = self.provider.discover(&server_url).await?;
        let mut cached = false;
        let customer_client = if own.is_none() {
            self.repository
                .customer_client(session.customer_id, app.id.as_str(), None)
                .await?
        } else {
            None
        };
        let mut client = if let Some((tenant, record)) = &own {
            self.open_tenant_client(session.customer_id, app.id.as_str(), tenant, record)
                .await?
        } else if let Some(record) = &customer_client {
            self.open_customer_client(session.customer_id, app.id.as_str(), record)
                .await?
        } else if app.customer_app {
            let record = self
                .repository
                .customer_app(session.customer_id, &session.user_id, app.id.as_str())
                .await?
                .ok_or(Error::OAuth)?;
            self.client_for(
                session.customer_id,
                ClientRegistration::CustomerApp,
                &metadata.issuer,
                app.id.as_str(),
                &record.client_id,
                None,
            )
            .await?
        } else if app.client_registration == ClientRegistration::OwnApp {
            self.own_apps
                .get(app.id.as_str())
                .cloned()
                .ok_or(Error::OAuth)?
        } else if app.client_registration == ClientRegistration::Cimd && metadata.supports_cimd {
            Client {
                id: self.cimd_client_id(app, session.customer_id),
                secret: None,
                kind: ClientRegistration::Cimd,
            }
        } else if app.client_registration == ClientRegistration::Dcr && metadata.supports_dcr {
            let redirect_uri = self.redirect_uri(app, session.customer_id, ClientRegistration::Dcr);
            let (client, was_cached) = self
                .dcr_client(app, &server_url, &metadata.issuer, &redirect_uri, None)
                .await?;
            cached = was_cached;
            client
        } else {
            return Err(Error::OAuth);
        };
        let redirect_uri = self.redirect_uri(app, session.customer_id, client.kind);
        tracing::Span::current().record("registration_kind", registration_name(client.kind));
        let mut authorization = self
            .provider
            .authorize(&server_url, &redirect_uri, &client, &app.scopes)
            .await?;
        // Vendors purge DCR clients (Supabase drops unused ones), and the
        // authorize page is where that shows: ask it once before sending the
        // user there, and register again if it no longer knows the client.
        if cached && self.provider.rejects_client(&authorization.url).await {
            tracing::warn!("vendor rejected the cached DCR client; registering a new one");
            client = self
                .dcr_client(
                    app,
                    &server_url,
                    &metadata.issuer,
                    &redirect_uri,
                    Some(&client.id),
                )
                .await?
                .0;
            authorization = self
                .provider
                .authorize(&server_url, &redirect_uri, &client, &app.scopes)
                .await?;
        }
        if !app.authorize_params.is_empty() {
            let mut url = Url::parse(&authorization.url).map_err(|_| Error::OAuth)?;
            url.query_pairs_mut().extend_pairs(&app.authorize_params);
            authorization.url = url.into();
        }
        let verifier = Grant {
            access_token: authorization.verifier.to_string(),
            refresh_token: None,
            token_type: "pkce".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let state = OAuthState {
            state: authorization.state.clone(),
            customer_id: session.customer_id,
            user_id: session.user_id,
            app_id: session.app_id,
            redirect_url: session.redirect_url,
            client_id: client.id,
            issuer: metadata.issuer,
            kind: client.kind,
            verifier: self
                .cipher
                .seal(
                    session.customer_id,
                    state_context(&authorization.state),
                    &verifier,
                )
                .await?,
            expires_at: Utc::now() + SESSION_LIFETIME,
            traceparent,
            tenant: session.tenant,
            session_token: Some(session.token),
            created_at: Utc::now(),
        };
        self.save_state(&state).await?;
        Ok(authorization.url)
    }

    /// Starts the vendor's regular OAuth app flow; its callback saves the
    /// grant under `row_app_id`.
    #[expect(
        clippy::too_many_arguments,
        reason = "the API consent carries the session's whole context"
    )]
    pub(super) async fn api_authorize(
        &self,
        app: &App,
        api: &ApiOAuth,
        customer_id: Uuid,
        user_id: String,
        row_app_id: String,
        redirect_url: String,
        traceparent: Option<String>,
        session_token: Option<String>,
    ) -> Result<String, Error> {
        self.require_customer_client(customer_id, app).await?;
        let client = if let Some(record) = self
            .repository
            .customer_client(customer_id, app.id.as_str(), None)
            .await?
        {
            self.open_customer_client(customer_id, app.id.as_str(), &record)
                .await?
        } else {
            self.own_apps
                .get(app.id.as_str())
                .cloned()
                .ok_or(Error::OAuth)?
        };
        let mut state_bytes = Zeroizing::new([0_u8; 32]);
        rand::rng().fill_bytes(&mut *state_bytes);
        let state = URL_SAFE_NO_PAD.encode(*state_bytes);
        let mut url = Url::parse(&api.authorization_url).map_err(|_| Error::OAuth)?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &client.id)
            .append_pair("redirect_uri", &self.callback_url(app.id.as_str()))
            .append_pair("state", &state);
        // The app's scopes win their parameter: never two of one name.
        let scopes_sent = !api.scopes.is_empty();
        url.query_pairs_mut().extend_pairs(
            api.authorize_params
                .iter()
                .filter(|(name, _)| !(scopes_sent && **name == api.scope_param)),
        );
        if scopes_sent {
            url.query_pairs_mut()
                .append_pair(&api.scope_param, &api.scopes.join(&api.scope_separator));
        }
        // These flows use the client secret, not PKCE: the sealed verifier is empty.
        let verifier = Grant {
            access_token: String::new(),
            refresh_token: None,
            token_type: "pkce".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let oauth_state = OAuthState {
            verifier: self
                .cipher
                .seal(customer_id, state_context(&state), &verifier)
                .await?,
            state,
            customer_id,
            user_id,
            app_id: row_app_id,
            redirect_url,
            client_id: client.id.clone(),
            issuer: API_ISSUER.to_owned(),
            kind: client.kind,
            expires_at: Utc::now() + SESSION_LIFETIME,
            traceparent,
            tenant: None,
            session_token,
            created_at: Utc::now(),
        };
        self.save_state(&oauth_state).await?;
        Ok(url.into())
    }

    /// The DCR client for this issuer, callback, and the app's scopes,
    /// registering one if none is stored or the stored one is `stale`. True
    /// when it came from storage.
    async fn dcr_client(
        &self,
        app: &App,
        server_url: &str,
        issuer: &str,
        redirect_uri: &str,
        stale: Option<&str>,
    ) -> Result<(Client, bool), Error> {
        let mut locked = self
            .repository
            .lock_client(issuer, redirect_uri, &app.scopes.join(" "))
            .await?;
        let stored = locked
            .get()
            .await?
            .filter(|record| stale != Some(record.id.as_str()));
        if let Some(record) = stored {
            let secret = match record.secret {
                Some(envelope) => {
                    let mut secret = self
                        .cipher
                        .open(Uuid::nil(), client_context(issuer, redirect_uri), &envelope)
                        .await?;
                    Some(Zeroizing::new(std::mem::take(&mut secret.access_token)))
                }
                None => None,
            };
            locked.commit().await?;
            let client = Client {
                id: record.id,
                secret,
                kind: ClientRegistration::Dcr,
            };
            return Ok((client, true));
        }
        let client = self
            .provider
            .register(server_url, redirect_uri, &app.scopes)
            .await?;
        let secret = if let Some(value) = &client.secret {
            let grant = Grant {
                access_token: value.to_string(),
                refresh_token: None,
                token_type: "client_secret".into(),
                expires_at: None,
                scopes: vec![],
                refresh_by: None,
            };
            Some(
                self.cipher
                    .seal(Uuid::nil(), client_context(issuer, redirect_uri), &grant)
                    .await?,
            )
        } else {
            None
        };
        locked
            .upsert(OAuthClientRecord {
                id: client.id.clone(),
                secret,
            })
            .await?;
        locked.commit().await?;
        Ok((client, false))
    }

    /// Saves the state a user is about to take to the vendor's authorize
    /// page, which is the funnel's `sent_to_vendor`.
    async fn save_state(&self, state: &OAuthState) -> Result<(), Error> {
        self.repository.save_state(state).await?;
        self.funnel_state(state, FunnelStep::SentToVendor, None, None, None)
            .await;
        Ok(())
    }
}

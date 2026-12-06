//! The setup steps before a vendor's page: the customer's own app, the
//! account's tenant and its OAuth client, an API key, and the admin's org setup.

use connect_registry::{App, Byo, OrgSetup};
use tracing::Instrument as _;
use uuid::Uuid;

use crate::domain::{funnel::attempt_id, trace::continue_trace};
use connect_core::domain::{Error, Grant};

use super::{
    OAuthService,
    contexts::{api_key_context, client_context, tenant_client_context},
    models::{
        ApiKeyCheck, ApiKeySetup, CustomerAppRecord, CustomerAppSetup, RequiredOrgSetup, Session,
        TenantClientRecord, TenantClientSetup, TenantSetup,
    },
};

/// The longest API key Connect takes.
const MAX_API_KEY_BYTES: usize = 1024;

fn valid_slack_client(client_id: &str, client_secret: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    client_id
        .split_once('.')
        .is_some_and(|(team, app)| digits(team) && digits(app))
        && (16..=128).contains(&client_secret.len())
        && client_secret.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Slack's page for creating an app.
const SLACK_NEW_APP_URL: &str = "https://api.slack.com/apps";

/// Slack's prefilled "create from a manifest" link for the user's own app.
fn slack_manifest_url(scopes: &[String], callback_url: &str) -> String {
    let manifest = serde_json::json!({
        "display_information": { "name": "Macro Connect" },
        "oauth_config": {
            "redirect_urls": [callback_url],
            "scopes": { "user": scopes },
        },
        "settings": {
            "org_deploy_enabled": false,
            "socket_mode_enabled": false,
            "token_rotation_enabled": false,
            "is_mcp_enabled": true,
        },
    });
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("new_app", "1")
        .append_pair("manifest_json", &manifest.to_string())
        .finish();
    format!("{SLACK_NEW_APP_URL}?{query}")
}

/// Whether the app's accounts bring their own OAuth client and connection.
pub(super) fn byo(app: &App) -> Option<Byo> {
    app.tenant.as_ref().and_then(|tenant| tenant.byo)
}

/// The admin's steps Connect shows before the vendor's page, for the account
/// this connect chose: none when the app can't fail on them, or when its
/// accounts bring their own client, whose page stands in for them.
fn required_org_setup(app: &App, tenant: Option<&str>) -> Option<OrgSetup> {
    if app
        .tenant
        .as_ref()
        .is_some_and(|config| config.byo.is_some())
    {
        return None;
    }
    app.org_setup_for(tenant).filter(|setup| setup.required)
}

impl OAuthService {
    /// The setup page's contents when this session's app connects through
    /// the user's own app; None for every other app.
    pub async fn customer_app_setup(&self, token: &str) -> Result<Option<CustomerAppSetup>, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        if !app.customer_app {
            return Ok(None);
        }
        let stored = self
            .repository
            .customer_app(session.customer_id, &session.user_id, app.id.as_str())
            .await?;
        Ok(Some(CustomerAppSetup {
            manifest_url: slack_manifest_url(&app.scopes, &self.callback_url(app.id.as_str())),
            stored_client_id: stored.map(|record| record.client_id),
        }))
    }

    /// The org setup to show before sending the user to the vendor; None for an
    /// app that can't fail on it.
    pub async fn required_org_setup(&self, token: &str) -> Result<Option<RequiredOrgSetup>, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        Ok(
            required_org_setup(app, session.tenant.as_deref()).map(|setup| RequiredOrgSetup {
                app_name: app.name.clone(),
                allowlist_url: setup.allowlist.map(|kind| self.allowlist_url(kind)),
                setup,
            }),
        )
    }

    /// The connect page's tenant field for this session's app; None for an app
    /// whose address is the same for everyone.
    pub async fn tenant_setup(&self, token: &str) -> Result<Option<TenantSetup>, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let Some(tenant) = &app.tenant else {
            return Ok(None);
        };
        let stored = self
            .repository
            .tenant(session.customer_id, &session.user_id, app.id.as_str())
            .await?
            .map(|connected| connected.tenant);
        Ok(Some(TenantSetup {
            app_name: app.name.clone(),
            label: tenant.label.clone(),
            help: tenant.help.clone(),
            stored,
            byo: tenant.byo.is_some(),
            choices: tenant
                .choices
                .iter()
                .map(|choice| (choice.value.clone(), choice.label.clone()))
                .collect(),
            chosen: session.tenant,
        }))
    }

    /// The page that takes an account's own client and connection from its
    /// admin, when this session has to show it: the account has none and the
    /// app needs one, or the admin asked to set one (`asked`). None otherwise.
    pub async fn tenant_client_setup(
        &self,
        token: &str,
        asked: bool,
    ) -> Result<Option<TenantClientSetup>, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let (Some(byo), Some(setup), Some(tenant)) = (byo(app), &app.org_setup, &session.tenant)
        else {
            return Ok(None);
        };
        let stored = self
            .repository
            .tenant_client(session.customer_id, app.id.as_str(), tenant, None)
            .await?;
        if !asked && (stored.is_some() || byo == Byo::Optional) {
            return Ok(None);
        }
        Ok(Some(TenantClientSetup {
            app_name: app.name.clone(),
            mcp_url: app.mcp_url_for(Some(tenant)),
            setup: setup.clone(),
            allowlist_url: setup.allowlist.map(|kind| self.allowlist_url(kind)),
            stored_client_id: stored.map(|record| record.client_id),
        }))
    }

    /// Holds the client and connection an admin entered with this connect
    /// session. They become the account's when a consent through them works.
    pub async fn save_tenant_client(
        &self,
        token: &str,
        connection_url: &str,
        client_id: &str,
        client_secret: &str,
    ) -> Result<(), Error> {
        self.in_setup_span("tenant_client", token, |session| {
            self.save_tenant_client_in(session, token, connection_url, client_id, client_secret)
        })
        .await
    }

    async fn save_tenant_client_in(
        &self,
        session: Result<Option<Session>, Error>,
        token: &str,
        connection_url: &str,
        client_id: &str,
        client_secret: &str,
    ) -> Result<(), Error> {
        const INVALID: Error = Error::InvalidRequest("invalid_tenant_client");
        let session = session?.ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let tenant = session.tenant.as_deref().ok_or(INVALID)?;
        let mcp_url = app.byo_url(tenant, connection_url).ok_or(INVALID)?;
        let printable = |text: &str, max: usize| {
            (1..=max).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_graphic())
        };
        if !printable(client_id, 128) || !printable(client_secret, 512) {
            return Err(INVALID);
        }
        let grant = Grant {
            access_token: client_secret.to_owned(),
            refresh_token: None,
            token_type: "client_secret".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let secret = self
            .cipher
            .seal(
                session.customer_id,
                tenant_client_context(app.id.as_str(), tenant, client_id),
                &grant,
            )
            .await?;
        self.repository
            .save_tenant_client_setup(
                token,
                &TenantClientRecord {
                    client_id: client_id.to_owned(),
                    mcp_url,
                    secret,
                },
            )
            .await
    }

    /// The connect page's API key field, when this session has to show it:
    /// the app's API takes only keys, and the session holds none yet or the
    /// user is pasting one again (`asked`). None otherwise.
    pub async fn api_key_setup(
        &self,
        token: &str,
        asked: bool,
    ) -> Result<Option<ApiKeySetup>, Error> {
        let session = self
            .repository
            .get_session(token)
            .await?
            .ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let Some(api_key) = &app.api_key else {
            return Ok(None);
        };
        if !asked && self.repository.api_key_setup(token).await?.is_some() {
            return Ok(None);
        }
        Ok(Some(ApiKeySetup {
            app_name: app.name.clone(),
            label: api_key.label.clone(),
            help: api_key.help.clone(),
            settings_url: api_key.settings_url.clone(),
            prefix: api_key.prefix.clone(),
        }))
    }

    /// Checks the API key the user pasted with the vendor, then holds it with
    /// this connect session: it becomes the connection's when the MCP consent
    /// goes through. `invalid_api_key` before any request, `api_key_refused`
    /// when the vendor refuses it, `api_key_unchecked` when the vendor can't
    /// say. No error carries the key.
    pub async fn save_api_key(&self, token: &str, input: &str) -> Result<(), Error> {
        self.in_setup_span("api_key", token, |session| {
            self.save_api_key_in(session, token, input)
        })
        .await
    }

    async fn save_api_key_in(
        &self,
        session: Result<Option<Session>, Error>,
        token: &str,
        input: &str,
    ) -> Result<(), Error> {
        const INVALID: Error = Error::InvalidRequest("invalid_api_key");
        let session = session?.ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let api_key = app.api_key.as_ref().ok_or(INVALID)?;
        let key = input.trim();
        if !(1..=MAX_API_KEY_BYTES).contains(&key.len())
            || !key.bytes().all(|byte| byte.is_ascii_graphic())
            || api_key
                .prefix
                .as_deref()
                .is_some_and(|prefix| !key.starts_with(prefix))
        {
            return Err(INVALID);
        }
        match self.provider.check_api_key(&api_key.check_url, key).await {
            ApiKeyCheck::Accepted => {}
            ApiKeyCheck::Refused => return Err(Error::InvalidRequest("api_key_refused")),
            ApiKeyCheck::Failed => return Err(Error::InvalidRequest("api_key_unchecked")),
        }
        let grant = Grant {
            access_token: key.to_owned(),
            refresh_token: None,
            token_type: "api_key".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let envelope = self
            .cipher
            .seal(session.customer_id, api_key_context(token), &grant)
            .await?;
        self.repository.save_api_key_setup(token, &envelope).await
    }

    /// Stores the vendor account the user entered, for this connect and the
    /// connection it makes.
    pub async fn save_tenant(&self, token: &str, input: &str) -> Result<(), Error> {
        self.in_setup_span("tenant", token, |session| {
            self.save_tenant_in(session, token, input)
        })
        .await
    }

    async fn save_tenant_in(
        &self,
        session: Result<Option<Session>, Error>,
        token: &str,
        input: &str,
    ) -> Result<(), Error> {
        let session = session?.ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        let tenant = app
            .normalize_tenant(input)
            .ok_or(Error::InvalidRequest("invalid_tenant"))?;
        self.repository.save_session_tenant(token, &tenant).await
    }

    /// Stores the user's app. Both fields blank keeps the stored one.
    pub async fn save_customer_app(
        &self,
        token: &str,
        client_id: &str,
        client_secret: &str,
    ) -> Result<(), Error> {
        self.in_setup_span("customer_app", token, |session| {
            self.save_customer_app_in(session, client_id, client_secret)
        })
        .await
    }

    async fn save_customer_app_in(
        &self,
        session: Result<Option<Session>, Error>,
        client_id: &str,
        client_secret: &str,
    ) -> Result<(), Error> {
        let session = session?.ok_or(Error::InvalidState)?;
        let app = self.app(&session.app_id)?;
        if !app.customer_app {
            return Err(Error::InvalidRequest("invalid_customer_app"));
        }
        if client_id.is_empty() && client_secret.is_empty() {
            return self
                .repository
                .customer_app(session.customer_id, &session.user_id, app.id.as_str())
                .await?
                .map(|_| ())
                .ok_or(Error::InvalidRequest("invalid_customer_app"));
        }
        if !valid_slack_client(client_id, client_secret) {
            return Err(Error::InvalidRequest("invalid_customer_app"));
        }
        let grant = Grant {
            access_token: client_secret.to_owned(),
            refresh_token: None,
            token_type: "client_secret".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let secret = self
            .cipher
            .seal(
                Uuid::nil(),
                client_context(app.id.as_str(), client_id),
                &grant,
            )
            .await?;
        self.repository
            .save_customer_app(
                session.customer_id,
                &session.user_id,
                app.id.as_str(),
                &CustomerAppRecord {
                    client_id: client_id.to_owned(),
                    secret,
                },
            )
            .await
    }
}

impl OAuthService {
    /// Runs a setup form's save in its `connect.setup.save` span, which
    /// continues the session's trace as the authorize step does: the session
    /// is read first, so the span is parented before it starts.
    async fn in_setup_span<F, Fut>(
        &self,
        form: &'static str,
        token: &str,
        save: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(Result<Option<Session>, Error>) -> Fut,
        Fut: Future<Output = Result<(), Error>>,
    {
        let session = self.repository.get_session(token).await;
        let span = tracing::info_span!(
            "connect.setup.save",
            form,
            app_id = tracing::field::Empty,
            connect_attempt = %attempt_id(token),
            outcome = tracing::field::Empty,
        );
        if let Ok(Some(session)) = &session {
            continue_trace(&span, session.traceparent.as_deref());
            span.record("app_id", session.app_id.as_str());
        }
        let result = save(session).instrument(span.clone()).await;
        span.record(
            "outcome",
            match &result {
                Ok(()) => "saved",
                Err(Error::InvalidRequest(_)) => "rejected",
                Err(Error::InvalidState) => "expired",
                Err(_) => "error",
            },
        );
        result
    }
}

#[cfg(test)]
mod test;

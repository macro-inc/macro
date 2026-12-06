//! OAuth clients: which one a connect uses (Connect's own, a tenant's, a
//! customer's or a registered one), and a customer's own registered clients.

use chrono::{DateTime, Utc};
use connect_registry::{App, ClientRegistration, Status};
use uuid::Uuid;
use zeroize::Zeroizing;

use connect_core::domain::{Error, Grant};

use super::{
    OAuthService,
    contexts::{client_context, customer_client_context, tenant_client_context},
    grants::base_app_id,
    models::{
        Client, CustomerClientRecord, DeletedGrant, OAuthClientRecord, OAuthState,
        TenantClientRecord,
    },
    ports::LockedGrant,
    setup::byo,
};

/// The client of Connect's own app that minted a grant: the current one, or a
/// retired one Connect still holds. `None` when Connect holds neither: its
/// refresh token only refreshes with that client's credentials, so the user
/// must consent again.
fn own_app_client<'a>(
    current: Option<&'a Client>,
    retired: &'a [Client],
    client_id: &str,
) -> Option<&'a Client> {
    current
        .into_iter()
        .chain(retired)
        .find(|client| client.id == client_id)
}

/// How a client registration kind is spelled in spans and storage.
pub fn registration_name(kind: ClientRegistration) -> &'static str {
    match kind {
        ClientRegistration::Cimd => "cimd",
        ClientRegistration::Dcr => "dcr",
        ClientRegistration::OwnApp => "own_app",
        ClientRegistration::ApiKey => "api_key",
        ClientRegistration::CustomerApp => "customer_app",
    }
}

/// A customer's own OAuth client for one app, as the customer sees it.
pub struct CustomerClientInfo {
    /// The app the client is for.
    pub app_id: String,
    /// The client's id at the vendor.
    pub client_id: String,
    /// The callback to register with the vendor for this client.
    pub redirect_uri: String,
    /// When the customer registered it.
    pub created_at: DateTime<Utc>,
}

/// What a change to a customer's own client ended in, for its span.
fn client_outcome<T>(result: &Result<T, Error>, ok: &'static str) -> &'static str {
    match result {
        Ok(_) => ok,
        Err(Error::InvalidRequest(_)) => "rejected",
        Err(Error::NotFound) => "not_found",
        Err(Error::Conflict(_)) => "conflict",
        Err(_) => "error",
    }
}

impl OAuthService {
    /// The app's MCP server for this user: an app with a tenant needs the one
    /// they entered on the connect page. `locked` is a grant lock already
    /// held: the read goes through it rather than a second pool connection,
    /// which concurrent refreshes would starve.
    pub(super) async fn server_url(
        &self,
        app: &App,
        customer_id: Uuid,
        user_id: &str,
        locked: Option<&mut dyn LockedGrant>,
    ) -> Result<String, Error> {
        if app.tenant.is_none() {
            return Ok(app.mcp_url.clone());
        }
        let tenant = match locked {
            Some(locked) => locked.tenant(customer_id, user_id, app.id.as_str()).await?,
            None => {
                self.repository
                    .tenant(customer_id, user_id, app.id.as_str())
                    .await?
            }
        };
        // A connection made before the app asked for a tenant has none stored.
        let Some(tenant) = tenant else {
            return app
                .legacy_tenant()
                .map(|legacy| app.mcp_url_for(Some(legacy)))
                .ok_or(Error::InvalidRequest("tenant_required"));
        };
        let base = app.mcp_url_for(Some(&tenant.tenant));
        // Stored only after `byo_url` passed it; checked again because the
        // user's token goes wherever this says.
        Ok(tenant
            .mcp_url
            .filter(|url| url.starts_with(&format!("{base}/")))
            .unwrap_or(base))
    }

    /// The account's own client for a connect attempt: what its admin entered
    /// in this session, else what the account already connects through.
    pub(super) async fn attempt_tenant_client(
        &self,
        app: &App,
        customer_id: Uuid,
        tenant: &str,
        session_token: Option<&str>,
        client_id: Option<&str>,
    ) -> Result<Option<TenantClientRecord>, Error> {
        if byo(app).is_none() {
            return Ok(None);
        }
        if let Some(token) = session_token
            && let Some(setup) = self.repository.tenant_client_setup(token).await?
            && client_id.is_none_or(|id| id == setup.client_id)
        {
            return Ok(Some(setup));
        }
        self.repository
            .tenant_client(customer_id, app.id.as_str(), tenant, client_id)
            .await
    }

    pub(super) async fn open_tenant_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        tenant: &str,
        record: &TenantClientRecord,
    ) -> Result<Client, Error> {
        let mut secret = self
            .cipher
            .open(
                customer_id,
                tenant_client_context(app_id, tenant, &record.client_id),
                &record.secret,
            )
            .await?;
        Ok(Client {
            id: record.client_id.clone(),
            secret: Some(Zeroizing::new(std::mem::take(&mut secret.access_token))),
            kind: ClientRegistration::CustomerApp,
        })
    }

    pub(super) async fn open_customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        record: &CustomerClientRecord,
    ) -> Result<Client, Error> {
        let mut secret = self
            .cipher
            .open(
                customer_id,
                customer_client_context(app_id, &record.client_id),
                &record.secret,
            )
            .await?;
        Ok(Client {
            id: record.client_id.clone(),
            secret: Some(Zeroizing::new(std::mem::take(&mut secret.access_token))),
            kind: ClientRegistration::CustomerApp,
        })
    }

    fn customer_client_app(&self, app_id: &str) -> Result<&App, Error> {
        let app = self
            .apps
            .iter()
            .find(|app| app.id.as_str() == app_id && app.status == Status::Live)
            .ok_or(Error::NotFound)?;
        if app.client_registration == ClientRegistration::ApiKey
            || byo(app).is_some()
            || (app.client_registration != ClientRegistration::OwnApp && app.api.is_none())
        {
            return Err(Error::Conflict("client_not_supported"));
        }
        Ok(app)
    }

    /// Stores the customer's own client for `app_id`, replacing any before:
    /// `invalid_client` for an empty or NUL-bearing one, `not_found` for an
    /// app that isn't live, `client_not_supported` for one that can't take a
    /// customer's client. When it was stored.
    #[tracing::instrument(name = "connect.clients.set", skip_all, fields(customer_id = %customer_id, app_id = %connect_core::domain::models::log_app_id(app_id), outcome))]
    pub async fn register_customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        client_id: &str,
        client_secret: &str,
    ) -> Result<DateTime<Utc>, Error> {
        let result = self
            .save_customer_client(customer_id, app_id, client_id, client_secret)
            .await;
        // Recorded once, here.
        tracing::Span::current().record("outcome", client_outcome(&result, "saved"));
        result
    }

    async fn save_customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        client_id: &str,
        client_secret: &str,
    ) -> Result<DateTime<Utc>, Error> {
        self.customer_client_app(app_id)?;
        if client_id.trim().is_empty()
            || client_secret.trim().is_empty()
            || client_id.contains('\0')
            || client_secret.contains('\0')
        {
            return Err(Error::InvalidRequest("invalid_client"));
        }
        let secret = Grant {
            access_token: client_secret.to_owned(),
            refresh_token: None,
            token_type: "client_secret".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let envelope = self
            .cipher
            .seal(
                customer_id,
                customer_client_context(app_id, client_id),
                &secret,
            )
            .await?;
        self.repository
            .save_customer_client(customer_id, app_id, client_id, &envelope)
            .await
    }

    /// Registers the customer's own client for `app_id`, as the customer
    /// sees it.
    pub async fn register_customer_client_info(
        &self,
        customer_id: Uuid,
        app_id: &str,
        client_id: &str,
        client_secret: &str,
    ) -> Result<CustomerClientInfo, Error> {
        let created_at = self
            .register_customer_client(customer_id, app_id, client_id, client_secret)
            .await?;
        Ok(CustomerClientInfo {
            redirect_uri: self.callback_url(app_id),
            app_id: app_id.to_owned(),
            client_id: client_id.to_owned(),
            created_at,
        })
    }

    /// The customer's own clients, one per app.
    pub async fn customer_clients(
        &self,
        customer_id: Uuid,
    ) -> Result<Vec<CustomerClientInfo>, Error> {
        Ok(self
            .list_customer_clients(customer_id)
            .await?
            .into_iter()
            .map(|(app_id, client_id, created_at)| CustomerClientInfo {
                redirect_uri: self.callback_url(&app_id),
                app_id,
                client_id,
                created_at,
            })
            .collect())
    }

    /// The customer's own clients as stored: app id, client id, when.
    pub async fn list_customer_clients(
        &self,
        customer_id: Uuid,
    ) -> Result<Vec<(String, String, DateTime<Utc>)>, Error> {
        self.repository.customer_clients(customer_id).await
    }

    /// Drops the customer's own client for `app_id`; its grants keep it
    /// until their users connect again.
    #[tracing::instrument(name = "connect.clients.delete", skip_all, fields(customer_id = %customer_id, app_id = %connect_core::domain::models::log_app_id(app_id), outcome))]
    pub async fn delete_customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
    ) -> Result<(), Error> {
        let result = async {
            self.customer_client_app(app_id)?;
            self.repository
                .delete_customer_client(customer_id, app_id)
                .await
        }
        .await;
        // Recorded once, here.
        tracing::Span::current().record("outcome", client_outcome(&result, "deleted"));
        result
    }

    pub(super) async fn require_customer_client(
        &self,
        customer_id: Uuid,
        app: &App,
    ) -> Result<(), Error> {
        if byo(app).is_none()
            && (app.client_registration == ClientRegistration::OwnApp || app.api.is_some())
            && self.repository.self_serve(customer_id).await?
            && self
                .repository
                .customer_client(customer_id, app.id.as_str(), None)
                .await?
                .is_none()
        {
            return Err(Error::Conflict("own_client_required"));
        }
        Ok(())
    }

    pub(super) async fn client_for_state(&self, state: &OAuthState) -> Result<Client, Error> {
        self.client_for(
            state.customer_id,
            state.kind,
            &state.issuer,
            &state.app_id,
            &state.client_id,
            None,
        )
        .await
    }

    /// The client and its secret. `locked` is a grant lock already held, as
    /// in `server_url`.
    pub(super) async fn client_for(
        &self,
        customer_id: Uuid,
        kind: ClientRegistration,
        issuer: &str,
        app_id: &str,
        client_id: &str,
        mut locked: Option<&mut dyn LockedGrant>,
    ) -> Result<Client, Error> {
        let secret = match kind {
            ClientRegistration::OwnApp => {
                let app_id = base_app_id(app_id);
                let retired = self
                    .retired_own_apps
                    .get(app_id)
                    .map_or(&[][..], Vec::as_slice);
                return own_app_client(self.own_apps.get(app_id), retired, client_id)
                    .cloned()
                    .ok_or(Error::NeedsReauth);
            }
            ClientRegistration::Dcr => {
                // A replaced registration keeps its row, so its grants still
                // refresh with their own secret. No row: a public client.
                let found = match locked {
                    Some(locked) => locked.client(issuer, client_id).await?,
                    None => self.repository.get_client(issuer, client_id).await?,
                };
                match found {
                    Some((
                        redirect_uri,
                        OAuthClientRecord {
                            secret: Some(envelope),
                            ..
                        },
                    )) => {
                        let mut secret = self
                            .cipher
                            .open(
                                Uuid::nil(),
                                client_context(issuer, &redirect_uri),
                                &envelope,
                            )
                            .await?;
                        Some(Zeroizing::new(std::mem::take(&mut secret.access_token)))
                    }
                    _ => None,
                }
            }
            ClientRegistration::CustomerApp => {
                let customer = match locked.as_deref_mut() {
                    Some(locked) => {
                        locked
                            .customer_client(customer_id, base_app_id(app_id), client_id)
                            .await?
                    }
                    None => {
                        self.repository
                            .customer_client(customer_id, base_app_id(app_id), Some(client_id))
                            .await?
                    }
                };
                if let Some(record) = customer {
                    return self
                        .open_customer_client(customer_id, base_app_id(app_id), &record)
                        .await;
                }
                let envelope = match locked {
                    Some(locked) => {
                        locked
                            .customer_app_secret(base_app_id(app_id), client_id)
                            .await?
                    }
                    None => {
                        self.repository
                            .customer_app_secret(base_app_id(app_id), client_id)
                            .await?
                    }
                }
                .ok_or(Error::NeedsReauth)?;
                let mut secret = self
                    .cipher
                    .open(
                        Uuid::nil(),
                        client_context(base_app_id(app_id), client_id),
                        &envelope,
                    )
                    .await?;
                Some(Zeroizing::new(std::mem::take(&mut secret.access_token)))
            }
            _ => None,
        };
        Ok(Client {
            id: client_id.to_owned(),
            secret,
            kind,
        })
    }

    /// The deleted grant's OAuth client, as a refresh finds it. A secret that
    /// can't be found any more leaves the client's id, enough for a public
    /// client's revocation.
    pub(super) async fn revoke_client(
        &self,
        customer_id: Uuid,
        app: &App,
        deleted: &DeletedGrant,
    ) -> Option<Client> {
        let client_id = deleted.client_id.as_deref()?;
        let kind = deleted.kind?;
        let found = match deleted.issuer.as_deref() {
            Some(issuer) => {
                self.client_for(customer_id, kind, issuer, app.id.as_str(), client_id, None)
                    .await
            }
            None => Err(Error::NeedsReauth),
        };
        Some(found.unwrap_or_else(|error| {
            tracing::debug!(error = ?error, "revoking without the client's secret");
            Client {
                id: client_id.to_owned(),
                secret: None,
                kind,
            }
        }))
    }
}

#[cfg(test)]
mod test;

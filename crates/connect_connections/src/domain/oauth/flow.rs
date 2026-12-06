//! The connect flow's sequencing: which setup step a connect link shows, in
//! what order, what a refused form shows again, and what a failure becomes.
//! Handlers only parse the request and render the step.

use connect_core::domain::Error;

use super::{
    OAuthService,
    models::{ApiKeySetup, CustomerAppSetup, RequiredOrgSetup, TenantClientSetup, TenantSetup},
};

/// What a connect link shows next.
pub enum ConnectStep {
    /// The vendor's consent, at this authorization URL.
    Vendor(String),
    /// The user's own Slack app; `rejected` when the client entered wasn't one.
    CustomerApp {
        /// What the page shows.
        setup: CustomerAppSetup,
        /// Whether the client ID and secret just entered were refused.
        rejected: bool,
    },
    /// Which vendor account to connect.
    Tenant {
        /// What the page shows.
        setup: TenantSetup,
        /// What the user entered, when it wasn't an account.
        rejected: Option<String>,
    },
    /// The account's own OAuth client and MCP connection, from its admin.
    TenantClient {
        /// What the page shows.
        setup: TenantClientSetup,
        /// The connection URL entered, when what came with it wasn't usable.
        rejected: Option<String>,
    },
    /// The user's own API key, for an app whose API takes only keys.
    ApiKey {
        /// What the page shows.
        setup: ApiKeySetup,
        /// Why the key just pasted was refused.
        rejected: Option<ApiKeyRejection>,
    },
    /// The admin's steps before the vendor's page.
    OrgSetup(RequiredOrgSetup),
    /// The session ended while the user was on a setup page.
    Expired,
}

/// Why a pasted API key was refused. The key itself is never kept or shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiKeyRejection {
    /// Not the app's key shape (`invalid_api_key`).
    Invalid,
    /// The vendor refused it (`api_key_refused`).
    Refused,
    /// The vendor couldn't be asked (`api_key_unchecked`).
    Unchecked,
}

impl ApiKeyRejection {
    /// The rejection a save's error code stands for; `None` for any other.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "invalid_api_key" => Some(Self::Invalid),
            "api_key_refused" => Some(Self::Refused),
            "api_key_unchecked" => Some(Self::Unchecked),
            _ => None,
        }
    }
}

/// A submitted connect form, parsed by the handler.
pub enum ConnectSubmission {
    /// The user's API key.
    ApiKey(String),
    /// The vendor account chosen; `setup` when an admin asks to enter the
    /// account's own client even when it has one.
    Tenant {
        /// The account as entered or chosen.
        tenant: String,
        /// Whether the admin asked for the client setup page.
        setup: bool,
    },
    /// The account's own MCP connection and OAuth client.
    TenantClient {
        /// The connection URL as entered.
        connection_url: String,
        /// The client id, trimmed.
        client_id: String,
        /// The client secret, trimmed.
        client_secret: String,
    },
    /// The user's own Slack app.
    CustomerApp {
        /// The client id, trimmed.
        client_id: String,
        /// The client secret, trimmed.
        client_secret: String,
    },
}

/// What a connect page answers for an error.
pub enum ConnectFailure {
    /// The session expired or was used: the expired-link page.
    Expired,
    /// The consent needs the app's API key first: ask for it.
    AskApiKey(ApiKeySetup),
    /// Anything else: the customer hears of it with this error's code.
    Report(Error),
}

impl OAuthService {
    /// The step a connect link shows: the user's own app, the vendor account
    /// (passed once `proceed` follows a chosen one), the API key, the admin's
    /// org setup (not once `proceed`), then the vendor.
    pub async fn connect_page(&self, token: &str, proceed: bool) -> Result<ConnectStep, Error> {
        if let Some(setup) = self.customer_app_setup(token).await? {
            return Ok(ConnectStep::CustomerApp {
                setup,
                rejected: false,
            });
        }
        match self.tenant_setup(token).await? {
            // Past the org setup page that follows a chosen tenant.
            Some(setup) if proceed && setup.chosen.is_some() => {}
            Some(setup) => {
                return Ok(ConnectStep::Tenant {
                    setup,
                    rejected: None,
                });
            }
            None => {}
        }
        if let Some(setup) = self.api_key_setup(token, false).await? {
            return Ok(ConnectStep::ApiKey {
                setup,
                rejected: None,
            });
        }
        if !proceed && let Some(setup) = self.required_org_setup(token).await? {
            return Ok(ConnectStep::OrgSetup(setup));
        }
        self.authorize(token).await.map(ConnectStep::Vendor)
    }

    /// Saves a submitted connect form and says what follows: the same page
    /// again with what was refused, or the next step.
    pub async fn submit_connect_form(
        &self,
        token: &str,
        submission: ConnectSubmission,
    ) -> Result<ConnectStep, Error> {
        match submission {
            ConnectSubmission::ApiKey(api_key) => self.submit_api_key(token, &api_key).await,
            ConnectSubmission::Tenant { tenant, setup } => {
                self.submit_tenant(token, tenant, setup).await
            }
            ConnectSubmission::TenantClient {
                connection_url,
                client_id,
                client_secret,
            } => {
                self.submit_tenant_client(token, connection_url, &client_id, &client_secret)
                    .await
            }
            ConnectSubmission::CustomerApp {
                client_id,
                client_secret,
            } => {
                self.submit_customer_app(token, &client_id, &client_secret)
                    .await
            }
        }
    }

    /// What a connect page answers for `error`. Anything but an expired
    /// session or a missing API key is logged here.
    pub async fn connect_failure(&self, token: &str, error: Error) -> ConnectFailure {
        if matches!(error, Error::InvalidState) {
            return ConnectFailure::Expired;
        }
        // A consent the user reached without pasting the app's API key first
        // (another form went straight on, or a hand-made URL): ask for it.
        if matches!(error, Error::InvalidRequest("api_key_required"))
            && let Ok(Some(setup)) = self.api_key_setup(token, true).await
        {
            return ConnectFailure::AskApiKey(setup);
        }
        tracing::warn!(error = ?error, "connect failed before the vendor's page");
        ConnectFailure::Report(error)
    }

    async fn submit_customer_app(
        &self,
        token: &str,
        client_id: &str,
        client_secret: &str,
    ) -> Result<ConnectStep, Error> {
        match self
            .save_customer_app(token, client_id, client_secret)
            .await
        {
            Ok(()) => {}
            Err(Error::InvalidRequest("invalid_customer_app")) => {
                return Ok(match self.customer_app_setup(token).await? {
                    Some(setup) => ConnectStep::CustomerApp {
                        setup,
                        rejected: true,
                    },
                    None => ConnectStep::Expired,
                });
            }
            Err(error) => return Err(error),
        }
        self.authorize(token).await.map(ConnectStep::Vendor)
    }

    async fn submit_tenant(
        &self,
        token: &str,
        tenant: String,
        setup: bool,
    ) -> Result<ConnectStep, Error> {
        match self.save_tenant(token, &tenant).await {
            Ok(()) => {}
            Err(Error::InvalidRequest("invalid_tenant")) => {
                return Ok(match self.tenant_setup(token).await? {
                    Some(setup) => ConnectStep::Tenant {
                        setup,
                        rejected: Some(tenant),
                    },
                    None => ConnectStep::Expired,
                });
            }
            Err(error) => return Err(error),
        }
        if let Some(setup) = self.tenant_client_setup(token, setup).await? {
            return Ok(ConnectStep::TenantClient {
                setup,
                rejected: None,
            });
        }
        // The admin's steps for the account just chosen: Datadog's own site.
        if let Some(setup) = self.required_org_setup(token).await? {
            return Ok(ConnectStep::OrgSetup(setup));
        }
        self.authorize(token).await.map(ConnectStep::Vendor)
    }

    /// Checks and holds the pasted key, then goes on to the vendor's consent.
    /// Nothing here logs or shows the key: a refused one is pasted again.
    async fn submit_api_key(&self, token: &str, api_key: &str) -> Result<ConnectStep, Error> {
        match self.save_api_key(token, api_key).await {
            Ok(()) => {}
            Err(Error::InvalidRequest(code)) if ApiKeyRejection::from_code(code).is_some() => {
                return Ok(match self.api_key_setup(token, true).await? {
                    Some(setup) => ConnectStep::ApiKey {
                        setup,
                        rejected: ApiKeyRejection::from_code(code),
                    },
                    None => ConnectStep::Expired,
                });
            }
            Err(error) => return Err(error),
        }
        self.authorize(token).await.map(ConnectStep::Vendor)
    }

    async fn submit_tenant_client(
        &self,
        token: &str,
        connection_url: String,
        client_id: &str,
        client_secret: &str,
    ) -> Result<ConnectStep, Error> {
        match self
            .save_tenant_client(token, &connection_url, client_id, client_secret)
            .await
        {
            Ok(()) => {}
            Err(Error::InvalidRequest("invalid_tenant_client")) => {
                return Ok(match self.tenant_client_setup(token, true).await? {
                    Some(setup) => ConnectStep::TenantClient {
                        setup,
                        rejected: Some(connection_url),
                    },
                    None => ConnectStep::Expired,
                });
            }
            Err(error) => return Err(error),
        }
        self.authorize(token).await.map(ConnectStep::Vendor)
    }
}

#[cfg(test)]
mod test;

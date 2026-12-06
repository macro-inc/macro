//! The API's OpenAPI document: each context's paths, merged.

use crate::router::__path_health;
use connect_client::wire::{
    self, AppConnectionsSummary, CatalogEntry, ConnectSessionRequest, ConnectSessionResponse,
    Connection, ConnectionStatus, ConnectionsPage, ConnectionsSummary, DeleteResponse,
    ErrorResponse, ListedConnection, ListedUser, McpErrorResponse, OrgSetup, TokenResponse,
    UsersPage,
};
use utoipa::{
    Modify, OpenApi,
    openapi::security::{Http, HttpAuthScheme, SecurityScheme},
};

/// Each context's own paths, merged into the one document.
struct ContextApis;
impl Modify for ContextApis {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        openapi.merge(connect_accounts::inbound::AccountsApi::openapi());
        openapi.merge(connect_connections::inbound::ConnectionsApi::openapi());
        openapi.merge(connect_gateway::inbound::GatewayApi::openapi());
    }
}

struct SecurityAddon;
impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "customer_key",
                SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
            );
            components.add_security_scheme(
                "operator_key",
                SecurityScheme::Http(
                    utoipa::openapi::security::HttpBuilder::new()
                        .scheme(HttpAuthScheme::Bearer)
                        .description(Some(
                            "An operator key, and its second factor: the current TOTP code in the x-connect-operator-otp header",
                        ))
                        .build(),
                ),
            );
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    // The package that served it before the split, as the document has always said.
    info(title = "connect_service"),
    paths(health),
    components(schemas(CatalogEntry, OrgSetup, wire::ApiAuth, wire::CatalogStatus, wire::ClientRegistration, Connection, ConnectionStatus, ListedConnection, ConnectionsPage, ListedUser, UsersPage, AppConnectionsSummary, ConnectionsSummary, TokenResponse, DeleteResponse, ErrorResponse, McpErrorResponse, ConnectSessionRequest, ConnectSessionResponse, wire::Account, wire::CustomerStatus, wire::UpdateAccountRequest, wire::ApiKey, wire::CreateKeyRequest, wire::CreatedApiKey, wire::Usage, wire::KeyUsage, wire::DayUsage, wire::CurrentPeriod, wire::OperatorCustomer, wire::OperatorCustomerDetail, wire::CreateCustomerRequest, wire::CreatedCustomer, wire::UpdateCustomerRequest, wire::SignupRequest, wire::SignedUp, wire::SetCustomerClientRequest, wire::CustomerClient, connect_connections::domain::funnel::FunnelReport, connect_connections::domain::funnel::StepCount, connect_connections::domain::funnel::FunnelAttempt, connect_connections::domain::funnel::AttemptStep)),
    modifiers(&SecurityAddon, &ContextApis)
)]
struct ApiDoc;

/// The API's OpenAPI document, as `/openapi.json` serves it.
pub fn openapi() -> utoipa::openapi::OpenApi {
    ApiDoc::openapi()
}

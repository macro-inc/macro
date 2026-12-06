//! The public catalog: `/v1/catalog*` and its icons.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{StatusCode, header},
};
use connect_client::wire::{self, CatalogEntry, ErrorResponse, OAuthClient, OrgSetup};
use connect_registry::{Access, App, ClientRegistration, Connector, Status};
use serde::{Deserialize, de::DeserializeOwned};

use super::ConnectionsState;
use crate::domain::{
    catalog::{CatalogFilter, LISTED_BY_DEFAULT, select},
    oauth::OAuthService,
};
use connect_core::{domain::Error, inbound::api_error};
use connect_site::render::icon_version;

pub fn catalog_entry(oauth: &OAuthService, app: &App) -> CatalogEntry {
    CatalogEntry {
        id: app.id.as_str().to_owned(),
        name: app.name.clone(),
        description: app.description.clone(),
        access: app
            .access
            .iter()
            .map(|access| match access {
                Access::Mcp => "mcp".to_owned(),
                Access::Api => "api".to_owned(),
            })
            .collect(),
        status: match app.status {
            Status::Live => wire::CatalogStatus::Live,
            Status::Pending => wire::CatalogStatus::Pending,
        },
        connector: match app.connector {
            Connector::VendorMcp => wire::Connector::VendorMcp,
            Connector::Api => wire::Connector::Api,
        },
        client_registration: match app.client_registration {
            ClientRegistration::Cimd => wire::ClientRegistration::Cimd,
            ClientRegistration::Dcr => wire::ClientRegistration::Dcr,
            ClientRegistration::OwnApp => wire::ClientRegistration::OwnApp,
            ClientRegistration::ApiKey => wire::ClientRegistration::ApiKey,
            ClientRegistration::CustomerApp => wire::ClientRegistration::CustomerApp,
        },
        customer_app: app.customer_app,
        oauth_client: match app.client_registration {
            ClientRegistration::OwnApp => Some(OAuthClient::ManagedOauthApp),
            ClientRegistration::Cimd | ClientRegistration::Dcr => Some(OAuthClient::Dcr),
            ClientRegistration::ApiKey | ClientRegistration::CustomerApp => None,
        },
        scopes: app.scopes.clone(),
        api_scopes: app
            .api
            .as_ref()
            .map_or_else(Vec::new, |api| api.scopes.clone()),
        api_auth: app.access.contains(&Access::Api).then(|| {
            if app.api_key.is_some() {
                wire::ApiAuth::ApiKey
            } else {
                wire::ApiAuth::Oauth
            }
        }),
        probed: app.probed,
        mcp_url: app.mcp_url.clone(),
        icon_url: app.icon_svg.map(|icon| {
            format!(
                "{}/v1/catalog/{}/icon.svg?v={}",
                oauth.public_path(),
                app.id,
                icon_version(icon)
            )
        }),
        pipedream_app_slugs: app.pipedream_app_slugs.clone(),
        org_setup: app.org_setup.as_ref().map(|setup| OrgSetup {
            summary: setup.summary.clone(),
            steps: setup.steps.clone(),
            settings_url: setup.settings_url.clone(),
            required: setup.required,
            allowlist_url: setup.allowlist.map(|kind| oauth.allowlist_url(kind)),
        }),
    }
}

#[derive(Deserialize)]
pub struct CatalogQuery {
    status: Option<String>,
    access: Option<String>,
    client_registration: Option<String>,
}

/// A filter value in the registry's own spelling, or the given 400 code.
pub fn catalog_filter<T: DeserializeOwned>(
    text: &str,
    invalid: &'static str,
) -> Result<T, (StatusCode, Json<ErrorResponse>)> {
    serde_json::from_value(serde_json::Value::from(text))
        .map_err(|_| api_error(Error::InvalidRequest(invalid)))
}

#[utoipa::path(
    get,
    path = "/v1/catalog",
    params(
        ("status" = Option<String>, Query, description = "live (default), pending, or all"),
        ("access" = Option<String>, Query, description = "mcp or api"),
        ("client_registration" = Option<String>, Query, description = "cimd, dcr, own_app, api_key, or customer_app")
    ),
    responses(
        (status = 200, body = [CatalogEntry]),
        (status = 400, body = ErrorResponse, description = "invalid_status, invalid_access, or invalid_client_registration")
    )
)]
#[cfg_attr(
    feature = "test-support",
    expect(
        missing_docs,
        reason = "a doc comment on a utoipa handler becomes its summary, and /openapi.json stays byte for byte"
    )
)]
pub async fn catalog(
    State(state): State<ConnectionsState>,
    Query(query): Query<CatalogQuery>,
) -> Result<Json<Vec<CatalogEntry>>, (StatusCode, Json<ErrorResponse>)> {
    let status: Option<Status> = match query.status.as_deref() {
        None => Some(LISTED_BY_DEFAULT),
        Some("all") => None,
        Some(text) => Some(catalog_filter(text, "invalid_status")?),
    };
    let access: Option<Access> = query
        .access
        .as_deref()
        .map(|text| catalog_filter(text, "invalid_access"))
        .transpose()?;
    let registration: Option<ClientRegistration> = query
        .client_registration
        .as_deref()
        .map(|text| catalog_filter(text, "invalid_client_registration"))
        .transpose()?;
    let filter = CatalogFilter {
        status,
        access,
        registration,
    };
    Ok(Json(
        select(state.apps, &filter)
            .map(|app| catalog_entry(&state.oauth, app))
            .collect(),
    ))
}

#[utoipa::path(
    get,
    path = "/v1/catalog/{id}",
    params(("id" = String, Path, description = "Catalog app id")),
    responses(
        (status = 200, body = CatalogEntry),
        (status = 404, body = ErrorResponse, description = "not_found")
    )
)]
pub async fn catalog_app(
    State(state): State<ConnectionsState>,
    Path(id): Path<String>,
) -> Result<Json<CatalogEntry>, (StatusCode, Json<ErrorResponse>)> {
    state
        .apps
        .iter()
        .find(|app| app.id.as_str() == id)
        .map(|app| Json(catalog_entry(&state.oauth, app)))
        .ok_or_else(|| api_error(Error::NotFound))
}

#[utoipa::path(
    get,
    path = "/v1/catalog/{id}/icon.svg",
    params(("id" = String, Path, description = "Catalog app id")),
    responses(
        (status = 200, content_type = "image/svg+xml", body = String),
        (status = 404, description = "Unknown app or missing icon")
    )
)]
#[cfg_attr(
    feature = "test-support",
    expect(
        missing_docs,
        reason = "a doc comment on a utoipa handler becomes its summary, and /openapi.json stays byte for byte"
    )
)]
pub async fn icon(
    State(state): State<ConnectionsState>,
    Path(id): Path<String>,
) -> Result<([(header::HeaderName, &'static str); 2], &'static str), StatusCode> {
    let icon = state
        .apps
        .iter()
        .find(|app| app.id.as_str() == id)
        .and_then(|app| app.icon_svg)
        .ok_or(StatusCode::NOT_FOUND)?;
    // Pages link icons with a version in the query, so a changed icon is a new URL.
    Ok((
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        icon,
    ))
}

/// The catalog page's entries: every app not superseded, in registry order.
/// Its inputs are fixed for the process, so the site builds it once.
pub fn catalog_entries(apps: &[App], oauth: &OAuthService) -> Vec<CatalogEntry> {
    select(apps, &CatalogFilter::default())
        .map(|app| catalog_entry(oauth, app))
        .collect()
}

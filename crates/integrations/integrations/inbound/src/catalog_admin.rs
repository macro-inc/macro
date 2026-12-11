//! `/internal/connectors/catalog`: the catalog's write path for operators
//! (`docs/runbooks/connector-catalog.md`). Internal callers only, as
//! `DELETE /internal/connectors/user/{user}`; every change says who made it
//! and why, and is checked by the catalog admin service before it is
//! written with its history.
//!
//! These routes name sources: they are for operators, never for users.

use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post, put},
};
use chrono::{DateTime, Utc};
use integrations_core::catalog_admin::{
    AppNames, CatalogAdminError, CatalogAdminService, ChangeNote, MoveTarget,
};
use integrations_core::models::ConnectorId;
use integrations_core::serving::{
    CatalogTable, EndpointName, Icon, IntegrationApp, IntegrationRow, ServingStatus, SourceAppId,
    SourceState,
};
use integrations_core::source::SourceId;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
};

#[cfg(test)]
mod test;

/// What the catalog routes run on.
pub struct CatalogAdminRouterState<Auth> {
    admin: Arc<dyn CatalogAdminService>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<Auth> Clone for CatalogAdminRouterState<Auth> {
    fn clone(&self) -> Self {
        Self {
            admin: Arc::clone(&self.admin),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Auth> FromRef<CatalogAdminRouterState<Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &CatalogAdminRouterState<Auth>) -> Self {
        state.authorization_state.clone()
    }
}

impl<Auth> CatalogAdminRouterState<Auth> {
    /// The routes over the catalog's write path.
    pub fn new(
        admin: Arc<dyn CatalogAdminService>,
        authorization_state: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            admin,
            authorization_state,
        }
    }
}

/// The internal catalog routes.
pub fn catalog_admin_router<Auth, Global>(state: CatalogAdminRouterState<Auth>) -> Router<Global>
where
    Auth: MacroAuthorizationService,
    Global: Send + Sync,
{
    Router::new()
        .route("/internal/connectors/catalog", get(read_catalog::<Auth>))
        .route(
            "/internal/connectors/catalog/sources/{source}",
            put(put_source::<Auth>),
        )
        .route(
            "/internal/connectors/catalog/integrations",
            put(put_integrations::<Auth>),
        )
        .route(
            "/internal/connectors/catalog/integrations/{integration}/move",
            post(move_integration::<Auth>),
        )
        .route(
            "/internal/connectors/catalog/apps/{integration}",
            put(put_app::<Auth>),
        )
        .with_state(state)
}

/// A `sources` row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRowResponse {
    /// The source (`macro_connect`, `custom`, …).
    pub source: String,
    /// Its status.
    pub status: String,
    /// What users are told.
    pub user_copy: Option<String>,
    /// When the status last changed.
    pub status_since: DateTime<Utc>,
    /// Who changed it.
    pub status_set_by: String,
}

/// An `integration_sources` row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationRowResponse {
    /// Macro's id for the integration.
    pub integration: String,
    /// The source.
    pub source: String,
    /// The source's id for the app.
    pub source_app: String,
    /// Its status.
    pub status: String,
    /// What users are told.
    pub user_copy: Option<String>,
    /// The integration on the same source whose connection it is reached
    /// through; never listed alone.
    pub part_of: Option<String>,
    /// Macro endpoint name → the source's name.
    pub endpoints: BTreeMap<String, String>,
    /// When the status last changed.
    pub status_since: DateTime<Utc>,
    /// Who changed it.
    pub status_set_by: String,
}

/// An `integration_apps` row: what users call an integration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationAppResponse {
    /// Macro's id for the integration.
    pub integration: String,
    /// Its name.
    pub name: String,
    /// One line on what connecting it reaches.
    pub description: Option<String>,
    /// Its icon over its source's, if set.
    pub icon_url: Option<String>,
    /// When it was last set.
    pub set_at: DateTime<Utc>,
    /// Who set it.
    pub set_by: String,
}

/// The catalog tables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogTablesResponse {
    /// Every source.
    pub sources: Vec<SourceRowResponse>,
    /// Every `integration_sources` row, by integration then source.
    pub integrations: Vec<IntegrationRowResponse>,
    /// Every `integration_apps` row, by integration.
    #[serde(default)]
    pub apps: Vec<IntegrationAppResponse>,
}

/// `PUT /internal/connectors/catalog/sources/{source}`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PutSourceRequest {
    /// The new status.
    pub status: String,
    /// What users are told; none when absent or blank.
    #[serde(default)]
    pub user_copy: Option<String>,
    /// Who sets it.
    pub set_by: String,
    /// Why.
    pub reason: String,
}

/// One row to insert or update.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IntegrationRowRequest {
    /// Macro's id for the integration.
    pub integration: String,
    /// The source.
    pub source: String,
    /// The source's id for the app.
    pub source_app: String,
    /// Its status.
    pub status: String,
    /// What users are told.
    #[serde(default)]
    pub user_copy: Option<String>,
    /// The integration on the same source whose connection it is reached
    /// through, if any.
    #[serde(default)]
    pub part_of: Option<String>,
    /// Macro endpoint name → the source's name, where they differ.
    #[serde(default)]
    pub endpoints: BTreeMap<String, String>,
}

/// `PUT /internal/connectors/catalog/integrations`: rows, applied in order.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PutIntegrationsRequest {
    /// The rows.
    pub rows: Vec<IntegrationRowRequest>,
    /// Who sets them.
    pub set_by: String,
    /// Why.
    pub reason: String,
}

/// `POST /internal/connectors/catalog/integrations/{integration}/move`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MoveRequest {
    /// The new source.
    pub source: String,
    /// The source's id for the app.
    pub source_app: String,
    /// The integration on the new source whose connection it is reached
    /// through, if any.
    #[serde(default)]
    pub part_of: Option<String>,
    /// Macro endpoint name → the source's name, where they differ.
    #[serde(default)]
    pub endpoints: BTreeMap<String, String>,
    /// What users of the old row are told (the nudge).
    #[serde(default)]
    pub user_copy: Option<String>,
    /// Who moves it.
    pub set_by: String,
    /// Why.
    pub reason: String,
}

/// `PUT /internal/connectors/catalog/apps/{integration}`: what users call
/// it, replacing what was set.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PutAppRequest {
    /// Its name.
    pub name: String,
    /// One line on what connecting it reaches; none when absent or blank.
    #[serde(default)]
    pub description: Option<String>,
    /// Its icon (`https:` or `data:image/`) over its source's; its
    /// source's when absent.
    #[serde(default)]
    pub icon_url: Option<String>,
    /// Who sets it.
    pub set_by: String,
    /// Why.
    pub reason: String,
}

/// Why a catalog request failed.
#[derive(Debug, thiserror::Error)]
pub enum CatalogHttpError {
    /// A value in the request is malformed.
    #[error("{0}")]
    Invalid(String),
    /// The write path refused or failed.
    #[error(transparent)]
    Admin(#[from] CatalogAdminError),
}

impl IntoResponse for CatalogHttpError {
    fn into_response(self) -> axum::response::Response {
        let status = match &self {
            Self::Invalid(_) | Self::Admin(CatalogAdminError::BadRequest(_)) => {
                StatusCode::BAD_REQUEST
            }
            Self::Admin(
                CatalogAdminError::UnknownSource(_) | CatalogAdminError::NotListed { .. },
            ) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Admin(
                CatalogAdminError::MissingEndpoints { .. }
                | CatalogAdminError::NestedPartOf { .. }
                | CatalogAdminError::PartOfNotServing { .. }
                | CatalogAdminError::AppIsPartOf { .. }
                | CatalogAdminError::Invalid(_)
                | CatalogAdminError::Changed,
            ) => StatusCode::CONFLICT,
            Self::Admin(CatalogAdminError::Internal(_)) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        // The report stays in the trace.
        let message = match &self {
            Self::Admin(CatalogAdminError::Internal(_)) => {
                "the catalog could not be read or written".to_owned()
            }
            other => other.to_string(),
        };
        (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}

fn parse<T: std::str::FromStr>(value: &str) -> Result<T, CatalogHttpError>
where
    T::Err: std::fmt::Display,
{
    value
        .parse()
        .map_err(|error: T::Err| CatalogHttpError::Invalid(error.to_string()))
}

fn integration_id(value: &str) -> Result<ConnectorId, CatalogHttpError> {
    ConnectorId::parse(value).map_err(|error| CatalogHttpError::Invalid(error.to_string()))
}

fn part_of(value: Option<&str>) -> Result<Option<ConnectorId>, CatalogHttpError> {
    value.map(integration_id).transpose()
}

fn source_app(value: &str) -> Result<SourceAppId, CatalogHttpError> {
    SourceAppId::parse(value).map_err(|error| CatalogHttpError::Invalid(error.to_string()))
}

fn endpoints(
    renames: BTreeMap<String, String>,
) -> Result<BTreeMap<EndpointName, String>, CatalogHttpError> {
    renames
        .into_iter()
        .map(|(name, source_name)| {
            let name = EndpointName::parse(&name)
                .map_err(|error| CatalogHttpError::Invalid(error.to_string()))?;
            match source_name.trim().is_empty() {
                true => Err(CatalogHttpError::Invalid(format!(
                    "endpoint `{name}` renames to nothing"
                ))),
                false => Ok((name, source_name)),
            }
        })
        .collect()
}

fn note(set_by: String, reason: String) -> ChangeNote {
    ChangeNote { set_by, reason }
}

impl From<&SourceState> for SourceRowResponse {
    fn from(state: &SourceState) -> Self {
        Self {
            source: state.source.to_string(),
            status: state.status.to_string(),
            user_copy: state.user_copy.clone(),
            status_since: state.status_since,
            status_set_by: state.status_set_by.clone(),
        }
    }
}

impl From<&IntegrationRow> for IntegrationRowResponse {
    fn from(row: &IntegrationRow) -> Self {
        Self {
            integration: row.integration.to_string(),
            source: row.source.to_string(),
            source_app: row.source_app.to_string(),
            status: row.status.to_string(),
            user_copy: row.user_copy.clone(),
            part_of: row.part_of.as_ref().map(ToString::to_string),
            endpoints: row
                .endpoints
                .iter()
                .map(|(name, source_name)| (name.to_string(), source_name.clone()))
                .collect(),
            status_since: row.status_since,
            status_set_by: row.status_set_by.clone(),
        }
    }
}

impl From<&IntegrationApp> for IntegrationAppResponse {
    fn from(app: &IntegrationApp) -> Self {
        Self {
            integration: app.id.to_string(),
            name: app.name.clone(),
            description: app.description.clone(),
            icon_url: app.icon.as_ref().map(ToString::to_string),
            set_at: app.set_at,
            set_by: app.set_by.clone(),
        }
    }
}

impl From<&CatalogTable> for CatalogTablesResponse {
    fn from(table: &CatalogTable) -> Self {
        let mut integrations: Vec<IntegrationRowResponse> =
            table.rows().iter().map(Into::into).collect();
        integrations.sort_by(|left, right| {
            (&left.integration, &left.source).cmp(&(&right.integration, &right.source))
        });
        Self {
            sources: table.sources().map(Into::into).collect(),
            integrations,
            apps: table.apps().map(Into::into).collect(),
        }
    }
}

/// The catalog tables as they stand, read afresh.
#[tracing::instrument(skip_all, err)]
async fn read_catalog<Auth: MacroAuthorizationService>(
    State(state): State<CatalogAdminRouterState<Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
) -> Result<Json<CatalogTablesResponse>, CatalogHttpError> {
    let table = state.admin.table().await?;
    Ok(Json(CatalogTablesResponse::from(table.as_ref())))
}

/// Set a source's status and copy (an outage on every row it serves).
#[tracing::instrument(skip_all, fields(source = %source), err)]
async fn put_source<Auth: MacroAuthorizationService>(
    State(state): State<CatalogAdminRouterState<Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(source): Path<String>,
    Json(request): Json<PutSourceRequest>,
) -> Result<StatusCode, CatalogHttpError> {
    let source: SourceId = state.admin.source(&source)?;
    let status: ServingStatus = parse(&request.status)?;
    state
        .admin
        .set_source(
            source,
            status,
            request.user_copy,
            &note(request.set_by, request.reason),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Insert or update rows, in the order given.
#[tracing::instrument(skip_all, fields(rows = request.rows.len()), err)]
async fn put_integrations<Auth: MacroAuthorizationService>(
    State(state): State<CatalogAdminRouterState<Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Json(request): Json<PutIntegrationsRequest>,
) -> Result<StatusCode, CatalogHttpError> {
    let rows = request
        .rows
        .into_iter()
        .map(|row| {
            Ok(IntegrationRow {
                integration: integration_id(&row.integration)?,
                source: state.admin.source(&row.source)?,
                source_app: source_app(&row.source_app)?,
                status: parse(&row.status)?,
                user_copy: row.user_copy,
                part_of: part_of(row.part_of.as_deref())?,
                endpoints: endpoints(row.endpoints)?,
                // The writer keeps or sets both.
                status_since: Utc::now(),
                status_set_by: request.set_by.clone(),
            })
        })
        .collect::<Result<Vec<_>, CatalogHttpError>>()?;
    state
        .admin
        .put_rows(rows, &note(request.set_by, request.reason))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Move an integration to a new source: its serving row goes deprecating,
/// the new row comes in healthy, in one change.
#[tracing::instrument(skip_all, fields(integration = %integration), err)]
async fn move_integration<Auth: MacroAuthorizationService>(
    State(state): State<CatalogAdminRouterState<Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(integration): Path<String>,
    Json(request): Json<MoveRequest>,
) -> Result<StatusCode, CatalogHttpError> {
    let integration = integration_id(&integration)?;
    let target = MoveTarget {
        source: state.admin.source(&request.source)?,
        source_app: source_app(&request.source_app)?,
        part_of: part_of(request.part_of.as_deref())?,
        endpoints: endpoints(request.endpoints)?,
        user_copy: request.user_copy,
    };
    state
        .admin
        .move_integration(&integration, target, &note(request.set_by, request.reason))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Set what users call an integration: its name, description and icon.
#[tracing::instrument(skip_all, fields(integration = %integration), err)]
async fn put_app<Auth: MacroAuthorizationService>(
    State(state): State<CatalogAdminRouterState<Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(integration): Path<String>,
    Json(request): Json<PutAppRequest>,
) -> Result<StatusCode, CatalogHttpError> {
    let integration = integration_id(&integration)?;
    let icon = request
        .icon_url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(Icon::parse)
        .transpose()
        .map_err(|error| CatalogHttpError::Invalid(error.to_string()))?;
    let names = AppNames {
        name: request.name,
        description: request.description,
        icon,
    };
    state
        .admin
        .put_app(&integration, names, &note(request.set_by, request.reason))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

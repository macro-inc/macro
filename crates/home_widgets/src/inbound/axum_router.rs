//! The `/home-widgets` routes. Each is for a person in Macro's own app: a
//! scoped credential (an agent run's or an artifact page's), an account
//! manager's, a bot, an internal caller and any program are refused, so
//! nothing puts an item on someone's Home but their own click.

use std::sync::Arc;

use axum::extract::{FromRef, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use entity_access::domain::ports::EntityAccessService;
use entity_access::inbound::axum_extractors::EntityBodyAccessLevelExtractor;
use macro_authorization::{
    AccountHolderOrInternal, MacroAuthorizationExtractor, MacroAuthorizationService,
    MacroAuthorizationState, MacroUserAuthentication, UserOrInternalCaller, is_program_run,
};
use model_entity::EntityType;
use model_error_response::ErrorResponse;
use models_permissions::share_permission::access_level::ViewAccessLevel;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;

use crate::domain::api::HomeWidgetsApi;
use crate::domain::error::HomeWidgetError;
use crate::domain::models::{HomeWidget, WidgetItemKind, WidgetSettings, WidgetSize};

/// State for the widget routes.
pub struct HomeWidgetsRouterState<W, Svc, Auth> {
    /// The widget use cases.
    pub widgets: Arc<W>,
    /// Entity access, for the receipt adding a widget needs.
    pub access_service: Arc<Svc>,
    /// Request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<W, Svc, Auth> Clone for HomeWidgetsRouterState<W, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            widgets: Arc::clone(&self.widgets),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<W, Svc, Auth> FromRef<HomeWidgetsRouterState<W, Svc, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &HomeWidgetsRouterState<W, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

impl<W, Svc, Auth> FromRef<HomeWidgetsRouterState<W, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &HomeWidgetsRouterState<W, Svc, Auth>) -> Self {
        Arc::clone(&state.access_service)
    }
}

impl IntoResponse for HomeWidgetError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Forbidden | Self::PersonOnly => StatusCode::FORBIDDEN,
            Self::UnsupportedItem | Self::InvalidRequest(_) => StatusCode::BAD_REQUEST,
            Self::TooMany(_) => StatusCode::CONFLICT,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let message = match &self {
            Self::Internal(_) => {
                tracing::error!(error = ?self, "home widget internal error");
                "internal server error".to_owned()
            }
            error => error.to_string(),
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

/// The person in Macro's app making the request: never an internal caller
/// or a program.
fn person_in_app<Auth>(
    caller: &MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: &HeaderMap,
) -> Result<MacroUserAuthentication, HomeWidgetError> {
    let authorization = &caller.authorization;
    if authorization.caller != UserOrInternalCaller::User
        || is_program_run(authorization.user.attribution(), headers)
    {
        return Err(HomeWidgetError::PersonOnly);
    }
    Ok(authorization.user.clone())
}

fn org_id(user: &MacroUserAuthentication) -> Option<i64> {
    user.user_context.organization_id.map(i64::from)
}

/// How a widget shows its item.
#[derive(Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HomeWidgetSettings {
    /// An artifact's scene id; `null` or absent is the main page. Other items
    /// ignore it.
    #[serde(default)]
    pub scene: Option<String>,
    /// An artifact's props, name to string, number or boolean, for the
    /// page's `macro.props`. The app passes the page only those its version
    /// declares, of their type; other items ignore them.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub props: Map<String, Value>,
    /// The widget's last measured height in pixels; `null` until measured.
    #[serde(default)]
    pub height: Option<u32>,
    /// The cells it spans on desktop Home's grid; `null` or absent until the
    /// person resizes it, when it spans half the grid at its content's height.
    #[serde(default)]
    pub size: Option<HomeWidgetSize>,
}

/// The cells a widget spans on desktop Home's grid.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HomeWidgetSize {
    /// Columns, 1 to 4.
    pub columns: u8,
    /// Rows, 2 to 12.
    pub rows: u8,
}

impl HomeWidgetSettings {
    fn into_settings(self) -> Result<WidgetSettings, HomeWidgetError> {
        let size = self
            .size
            .map(|size| WidgetSize::new(size.columns, size.rows))
            .transpose()?;
        Ok(WidgetSettings::new(self.scene, self.props, self.height)?.with_size(size))
    }
}

/// `POST /home-widgets`: the item to add, and how it shows.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddHomeWidgetRequest {
    /// `document` or `database`; Home shows no other kind.
    // Inlined so it doesn't claim the shared `EntityType` component name.
    #[schema(inline)]
    pub entity_type: EntityType,
    /// The item's id.
    pub entity_id: String,
    /// How it shows.
    #[serde(default)]
    pub settings: HomeWidgetSettings,
}

/// An item on the caller's Home.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HomeWidgetResponse {
    /// What kind of item it is.
    pub item_type: WidgetItemKind,
    /// The item's id.
    pub item_id: String,
    /// Its name.
    pub name: String,
    /// Its owner.
    pub owner_id: String,
    /// A document's file type (`md`, `pdf`, `canvas`, `artifact`, ...);
    /// `null` for a database.
    pub file_type: Option<String>,
    /// How it shows.
    pub settings: HomeWidgetSettings,
    /// When it was added.
    pub added_at: DateTime<Utc>,
}

impl From<HomeWidget> for HomeWidgetResponse {
    fn from(widget: HomeWidget) -> Self {
        Self {
            item_type: widget.item.kind(),
            item_id: widget.item.id(),
            settings: HomeWidgetSettings {
                scene: widget.settings.scene().map(str::to_owned),
                props: widget.settings.props().clone(),
                height: widget.settings.height(),
                size: widget.settings.size().map(|size| HomeWidgetSize {
                    columns: size.columns(),
                    rows: size.rows(),
                }),
            },
            name: widget.name,
            owner_id: widget.owner_id,
            file_type: widget.file_type,
            added_at: widget.added_at,
        }
    }
}

/// `GET /home-widgets`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HomeWidgetsResponse {
    /// In their order on Home; only items the caller can still open.
    pub widgets: Vec<HomeWidgetResponse>,
}

/// `PUT /home-widgets/order`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HomeWidgetOrderRequest {
    /// The caller's widgets' item ids in their new order; any not named
    /// follow.
    pub item_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ItemIdPath {
    item_id: String,
}

/// The items on the caller's Home that they can still open, in order.
#[utoipa::path(
    tag = "home_widgets",
    get,
    path = "/home-widgets",
    operation_id = "list_home_widgets",
    responses(
        (status = 200, body = HomeWidgetsResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn list_handler<W, Svc, Auth>(
    State(state): State<HomeWidgetsRouterState<W, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
) -> Result<Json<HomeWidgetsResponse>, HomeWidgetError>
where
    W: HomeWidgetsApi,
    Auth: MacroAuthorizationService,
{
    let user = person_in_app(&caller, &headers)?;
    let widgets = state
        .widgets
        .list(&user.macro_user_id, org_id(&user))
        .await?;
    Ok(Json(HomeWidgetsResponse {
        widgets: widgets.into_iter().map(Into::into).collect(),
    }))
}

/// Add a document or a database last on the caller's Home. Anyone who can
/// open it can add it, only for themselves; adding it again keeps it as it
/// is.
#[utoipa::path(
    tag = "home_widgets",
    post,
    path = "/home-widgets",
    operation_id = "add_home_widget",
    request_body = AddHomeWidgetRequest,
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 409, description = "Home shows as many widgets as it holds", body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn add_handler<W, Svc, Auth>(
    State(state): State<HomeWidgetsRouterState<W, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    access: EntityBodyAccessLevelExtractor<ViewAccessLevel, Svc, AddHomeWidgetRequest, Auth>,
) -> Result<StatusCode, HomeWidgetError>
where
    W: HomeWidgetsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let user = person_in_app(&caller, &headers)?;
    state
        .widgets
        .add(
            &access.entity_access_receipt,
            org_id(&user),
            access.inner.settings.into_settings()?,
            Utc::now(),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Replace the settings of the caller's widget of an item. Needs no access
/// to it: it is their own widget. 404 when it is not on their Home.
#[utoipa::path(
    tag = "home_widgets",
    patch,
    path = "/home-widgets/{item_id}",
    operation_id = "update_home_widget",
    params(("item_id" = String, Path, description = "The item's id")),
    request_body = HomeWidgetSettings,
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn update_handler<W, Svc, Auth>(
    State(state): State<HomeWidgetsRouterState<W, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<ItemIdPath>,
    Json(body): Json<HomeWidgetSettings>,
) -> Result<StatusCode, HomeWidgetError>
where
    W: HomeWidgetsApi,
    Auth: MacroAuthorizationService,
{
    let user = person_in_app(&caller, &headers)?;
    state
        .widgets
        .update(&user.macro_user_id, &path.item_id, body.into_settings()?)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Remove an item from the caller's Home. Needs no access to it.
#[utoipa::path(
    tag = "home_widgets",
    delete,
    path = "/home-widgets/{item_id}",
    operation_id = "remove_home_widget",
    params(("item_id" = String, Path, description = "The item's id")),
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn remove_handler<W, Svc, Auth>(
    State(state): State<HomeWidgetsRouterState<W, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<ItemIdPath>,
) -> Result<StatusCode, HomeWidgetError>
where
    W: HomeWidgetsApi,
    Auth: MacroAuthorizationService,
{
    let user = person_in_app(&caller, &headers)?;
    state
        .widgets
        .remove(&user.macro_user_id, &path.item_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Put the caller's Home widgets in a new order.
#[utoipa::path(
    tag = "home_widgets",
    put,
    path = "/home-widgets/order",
    operation_id = "reorder_home_widgets",
    request_body = HomeWidgetOrderRequest,
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn reorder_handler<W, Svc, Auth>(
    State(state): State<HomeWidgetsRouterState<W, Svc, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Json(body): Json<HomeWidgetOrderRequest>,
) -> Result<StatusCode, HomeWidgetError>
where
    W: HomeWidgetsApi,
    Auth: MacroAuthorizationService,
{
    let user = person_in_app(&caller, &headers)?;
    state
        .widgets
        .reorder(&user.macro_user_id, body.item_ids)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The OpenAPI description of the widget routes.
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        list_handler,
        add_handler,
        update_handler,
        remove_handler,
        reorder_handler,
    ),
    components(schemas(
        AddHomeWidgetRequest,
        HomeWidgetSettings,
        HomeWidgetSize,
        HomeWidgetResponse,
        HomeWidgetsResponse,
        HomeWidgetOrderRequest,
        WidgetItemKind,
    ))
)]
pub struct HomeWidgetsApiDoc;

/// The widget routes, to nest under `/home-widgets`.
pub fn router<W, Svc, Auth, S>(state: HomeWidgetsRouterState<W, Svc, Auth>) -> Router<S>
where
    W: HomeWidgetsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/",
            get(list_handler::<W, Svc, Auth>).post(add_handler::<W, Svc, Auth>),
        )
        .route("/order", put(reorder_handler::<W, Svc, Auth>))
        .route(
            "/{item_id}",
            patch(update_handler::<W, Svc, Auth>).delete(remove_handler::<W, Svc, Auth>),
        )
        .with_state(state)
}

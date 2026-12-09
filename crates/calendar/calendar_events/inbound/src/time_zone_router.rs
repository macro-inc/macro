//! A person's own time zone settings: the default every server reader of
//! their zone takes, and whether to ask when their device's zone differs.

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, State},
    http::{HeaderValue, StatusCode, header::CACHE_CONTROL},
    middleware::map_response,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Deserializer};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::UserOrInternal,
};

use calendar_events_core::{
    ports::CalendarTimeZoneService,
    time_zone::{TimeZoneSettings, TimeZoneSettingsChange, TimeZoneUpdate, parse_time_zone},
};

/// The settings service and authentication boundary.
pub struct CalendarTimeZoneRouterState<S, A> {
    service: Arc<S>,
    authorization_state: MacroAuthorizationState<A>,
}

impl<S, A> Clone for CalendarTimeZoneRouterState<S, A> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S, A> CalendarTimeZoneRouterState<S, A> {
    /// Compose the domain service and authentication boundary.
    pub fn new(service: Arc<S>, authorization_state: MacroAuthorizationState<A>) -> Self {
        Self {
            service,
            authorization_state,
        }
    }
}

impl<S, A> FromRef<CalendarTimeZoneRouterState<S, A>> for MacroAuthorizationState<A> {
    fn from_ref(state: &CalendarTimeZoneRouterState<S, A>) -> Self {
        state.authorization_state.clone()
    }
}

/// `GET` and `PUT /time-zone`. Macro's own value: nothing here changes a
/// Google or Outlook calendar's zone.
pub fn time_zone_router<
    S: CalendarTimeZoneService,
    A: MacroAuthorizationService,
    T: Send + Sync + 'static,
>(
    state: CalendarTimeZoneRouterState<S, A>,
) -> Router<T> {
    Router::new()
        .route(
            "/time-zone",
            get(get_time_zone::<S, A>).put(set_time_zone::<S, A>),
        )
        .layer(map_response(private_no_store))
        .with_state(state)
}

async fn private_no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    response
}

/// Deserializes a field so that a missing key and an explicit `null`
/// are distinguishable: missing → outer `None`, `null` → `Some(None)`.
fn double_option<'de, T, D>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Deserialize::deserialize(de).map(Some)
}

/// A change to the caller's settings; an absent field is kept.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetTimeZoneSettingsBody {
    /// The IANA zone to store as the caller's, such as `America/New_York`.
    /// Omit to keep the current one; pass `null` to forget it, so the
    /// primary calendar's zone answers again.
    #[serde(default, deserialize_with = "double_option")]
    pub time_zone: Option<Option<String>>,
    /// Whether to ask when the device's zone differs.
    pub ask_to_update: Option<bool>,
}

/// Read the caller's zone (their setting, else their primary calendar's) and
/// prompt switch.
#[utoipa::path(get, path = "/time-zone", responses((status = 200, body = TimeZoneSettings)), tag = "calendar_events")]
pub async fn get_time_zone<S: CalendarTimeZoneService, A: MacroAuthorizationService>(
    State(state): State<CalendarTimeZoneRouterState<S, A>>,
    user: MacroAuthorizationExtractor<A, UserOrInternal>,
) -> Result<Json<TimeZoneSettings>, TimeZoneApiError> {
    let settings = state
        .service
        .time_zone_settings(user.authorization.user.macro_user_id.as_ref())
        .await?;
    Ok(Json(settings))
}

/// Store the caller's zone or prompt switch and return the settings as they
/// now read.
#[utoipa::path(
    put,
    path = "/time-zone",
    request_body = SetTimeZoneSettingsBody,
    responses(
        (status = 200, body = TimeZoneSettings),
        (status = 400, description = "The zone is not an IANA time zone name"),
    ),
    tag = "calendar_events"
)]
pub async fn set_time_zone<S: CalendarTimeZoneService, A: MacroAuthorizationService>(
    State(state): State<CalendarTimeZoneRouterState<S, A>>,
    user: MacroAuthorizationExtractor<A, UserOrInternal>,
    Json(body): Json<SetTimeZoneSettingsBody>,
) -> Result<Json<TimeZoneSettings>, TimeZoneApiError> {
    let time_zone = match body.time_zone {
        None => TimeZoneUpdate::Keep,
        Some(None) => TimeZoneUpdate::Clear,
        Some(Some(name)) => TimeZoneUpdate::Set(
            parse_time_zone(&name).map_err(|_| TimeZoneApiError(StatusCode::BAD_REQUEST))?,
        ),
    };
    let settings = state
        .service
        .set_time_zone_settings(
            user.authorization.user.macro_user_id.as_ref(),
            TimeZoneSettingsChange {
                time_zone,
                ask_to_update: body.ask_to_update,
            },
        )
        .await?;
    Ok(Json(settings))
}

/// A failed settings request, answered with its status.
#[derive(Debug)]
pub struct TimeZoneApiError(StatusCode);

impl IntoResponse for TimeZoneApiError {
    fn into_response(self) -> Response {
        let message = self
            .0
            .canonical_reason()
            .unwrap_or("time zone request failed");
        (self.0, Json(serde_json::json!({ "message": message }))).into_response()
    }
}

impl From<rootcause::Report> for TimeZoneApiError {
    fn from(error: rootcause::Report) -> Self {
        tracing::error!(error = ?error, "time zone settings request failed");
        Self(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

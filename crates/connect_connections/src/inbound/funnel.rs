//! The operator's read of the connect funnel (`domain::funnel`): per-step
//! counts and each attempt's steps for one app over a window.

use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use connect_client::wire::ErrorResponse;
use serde::Deserialize;
use uuid::Uuid;

use crate::{domain::funnel::FunnelReport, inbound::ConnectionsState};
use connect_core::{domain::Error, inbound::api_error};

pub const ROUTE: &str = "/v1/operator/funnel";

/// The window when none is asked for: the last 30 days.
const DEFAULT_WINDOW: Duration = Duration::days(30);
/// The longest window one read covers.
const MAX_WINDOW: Duration = Duration::days(366);

#[derive(Deserialize)]
pub struct FunnelQuery {
    app_id: Option<String>,
    from: Option<String>,
    to: Option<String>,
    customer_id: Option<String>,
}

/// A bound: an RFC 3339 instant, or a UTC date meaning its midnight.
fn instant(text: &str) -> Result<DateTime<Utc>, Error> {
    if let Ok(at) = DateTime::parse_from_rfc3339(text) {
        return Ok(at.with_timezone(&Utc));
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .ok()
        .and_then(|day| day.and_hms_opt(0, 0, 0))
        .map(|at| at.and_utc())
        .ok_or(Error::InvalidRequest("invalid_window"))
}

fn window(
    query: &FunnelQuery,
    now: DateTime<Utc>,
) -> Result<(DateTime<Utc>, DateTime<Utc>), Error> {
    let to = query.to.as_deref().map(instant).transpose()?.unwrap_or(now);
    let from = query
        .from
        .as_deref()
        .map(instant)
        .transpose()?
        .unwrap_or(to - DEFAULT_WINDOW);
    if from >= to || to - from > MAX_WINDOW {
        return Err(Error::InvalidRequest("invalid_window"));
    }
    Ok((from, to))
}

#[utoipa::path(
    get,
    path = "/v1/operator/funnel",
    params(
        ("app_id" = Option<String>, Query, description = "The app; slack by default"),
        ("from" = Option<String>, Query, description = "Attempts that started at or after this: RFC 3339, or a UTC date (YYYY-MM-DD). 30 days before `to` by default"),
        ("to" = Option<String>, Query, description = "And before this; now by default. At most 366 days after `from`"),
        ("customer_id" = Option<String>, Query, description = "Only this customer's attempts")
    ),
    responses(
        (status = 200, body = FunnelReport),
        (status = 400, body = ErrorResponse, description = "invalid_window"),
        (status = 401),
        (status = 404, body = ErrorResponse, description = "not_found: no such customer id")
    ),
    security(("operator_key" = []))
)]
pub async fn operator_funnel(
    State(state): State<ConnectionsState>,
    Query(query): Query<FunnelQuery>,
) -> Result<Json<FunnelReport>, (StatusCode, Json<ErrorResponse>)> {
    let report = async {
        let (from, to) = window(&query, Utc::now())?;
        let customer_id = query
            .customer_id
            .as_deref()
            .map(|id| Uuid::parse_str(id).map_err(|_| Error::NotFound))
            .transpose()?;
        let app_id = query.app_id.as_deref().unwrap_or("slack");
        state
            .oauth
            .funnel_report(app_id, customer_id, from, to)
            .await
    };
    report.await.map(Json).map_err(api_error)
}

#[cfg(test)]
mod test;

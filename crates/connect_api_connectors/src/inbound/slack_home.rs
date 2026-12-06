//! The disconnect pages a Slack Home's button opens. Public: the link is the
//! credential.

use std::sync::Arc;

use axum::{
    Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use connect_core::domain::ports::Disconnects;
use connect_site::{render, render::html_escape};

use crate::domain::slack_home::{Disconnected, ROUTE, SlackHomes};

/// What the disconnect pages need: the Homes, where the service runs with
/// them, and a way to disconnect.
#[derive(Clone)]
pub struct SlackHomeState {
    /// `None` where the service runs without Slack Homes: every link is
    /// then invalid.
    pub homes: Option<SlackHomes>,
    /// Disconnects as deleting a connection through the API does.
    pub disconnects: Arc<dyn Disconnects>,
}

/// The disconnect pages: GET confirms, POST disconnects.
pub fn slack_home_router<S: Clone + Send + Sync + 'static>(state: SlackHomeState) -> Router<S> {
    Router::new()
        .route(
            &format!("{ROUTE}/{{link}}"),
            get(confirm_page).post(disconnect),
        )
        .with_state(state)
}

/// GET never disconnects: Slack and link previews fetch links unasked.
async fn confirm_page(State(state): State<SlackHomeState>, Path(link): Path<String>) -> Response {
    let Some(homes) = &state.homes else {
        return page(StatusCode::NOT_FOUND, invalid_link_page());
    };
    match homes.linked(&link).await {
        Ok(Some(connection)) => page(StatusCode::OK, confirm_page_html(&connection.customer_name)),
        Ok(None) => page(StatusCode::NOT_FOUND, invalid_link_page()),
        Err(_) => page(StatusCode::INTERNAL_SERVER_ERROR, failed_page()),
    }
}

async fn disconnect(State(state): State<SlackHomeState>, Path(link): Path<String>) -> Response {
    let Some(homes) = &state.homes else {
        return page(StatusCode::NOT_FOUND, invalid_link_page());
    };
    match homes.disconnect_from_home(&link, &*state.disconnects).await {
        Ok(Disconnected::Done { customer_name }) => {
            page(StatusCode::OK, disconnected_page(&customer_name))
        }
        Ok(Disconnected::InvalidLink) => page(StatusCode::NOT_FOUND, invalid_link_page()),
        Err(_) => page(StatusCode::INTERNAL_SERVER_ERROR, failed_page()),
    }
}

/// The link is in the URL: keep it out of caches and other sites' logs.
fn page(status: StatusCode, html: String) -> Response {
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html(html),
    )
        .into_response()
}

fn confirm_page_html(customer_name: &str) -> String {
    let customer = html_escape(customer_name);
    render::bare(
        "Disconnect Slack",
        &format!(
            r#"<h1>Disconnect Slack from {customer}?</h1>
<p>{customer} and its agents will no longer reach your Slack through Macro Connect, and Connect revokes its Slack token.</p>
<form method="post"><button class="btn" type="submit">Disconnect</button></form>"#
        ),
    )
}

fn disconnected_page(customer_name: &str) -> String {
    let customer = html_escape(customer_name);
    render::bare(
        "Disconnected",
        &format!(
            r#"<h1>Disconnected</h1>
<p>Slack is no longer connected to {customer}. To connect it again, use {customer}.</p>"#
        ),
    )
}

fn invalid_link_page() -> String {
    render::bare(
        "This link is no longer valid",
        r#"<h1>This link is no longer valid</h1>
<p>Your Home in Slack gets a new disconnect link each time it refreshes. Open Macro Connect in Slack and use the Disconnect button there.</p>"#,
    )
}

fn failed_page() -> String {
    render::bare(
        "Couldn't disconnect",
        r#"<h1>Couldn't disconnect</h1>
<p>Something went wrong on our side. Try again from Macro Connect's Home in Slack.</p>"#,
    )
}

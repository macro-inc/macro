use axum::{Router, routing::post};
use search_service_core::adapters::SearchAdapters;

use crate::api::context::SearchHandlerState;

pub(in crate::api) mod agent_session;
pub(in crate::api) mod calendar_event;
pub(in crate::api) mod call_record;
pub(in crate::api::search) mod caller;
pub mod channel;
pub(in crate::api) mod chat;
pub(in crate::api) mod crm_company;
pub(in crate::api) mod document;
pub(in crate::api) mod email;
pub mod email_correspondents;
pub(in crate::api::search) mod email_operators;
pub(in crate::api::search) mod enrich;
pub(in crate::api) mod project;
pub(in crate::api::search) mod search_operators;
pub mod simple;
#[cfg(test)]
pub(in crate::api::search) mod span_capture;
pub(in crate::api::search) mod terms;
pub mod unified;

pub fn router<
    Adapters: SearchAdapters<IndexError = opensearch_client::error::OpensearchClientError>,
>() -> Router<SearchHandlerState<Adapters>> {
    Router::new()
        .route("/", post(unified::handler))
        .route("/email/correspondents", post(email_correspondents::handler))
        .nest("/simple", simple::router())
        .nest("/channel", channel::router())
}

#[derive(serde::Serialize, serde::Deserialize, Debug)]
pub struct SearchPaginationParams {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub cursor: Option<String>,
}

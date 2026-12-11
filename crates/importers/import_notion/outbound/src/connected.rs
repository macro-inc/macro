//! Reaching a user's Notion through their Notion connection: the connectors
//! services decide which connection counts and whether it provides Notion's
//! REST API, and put the account's credentials on each request.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use http::header::{CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use macro_user_id::user_id::MacroUserIdStr;
use {
    integrations_core::models::ApiHandle, integrations_core::models::ApiRequest,
    integrations_core::models::ConnectorId, integrations_core::models::ConnectorsError,
    integrations_core::served::Actor, integrations_core::service::ApiConnectionsService,
};

use super::rest::{
    NOTION_REQUEST_INTERVAL, NOTION_VERSION, NotionRead, NotionRestClient, NotionTransport,
    RequestPacer, TransportResponse,
};
use import_notion_core::ports::{NotionConnections, NotionError, TransportClass};

/// Notion's catalog app.
const NOTION_APP: &str = "notion";

/// Notion's REST API origin.
const NOTION_API_URL: &str = "https://api.notion.com";

/// Opens users' Notion workspaces through their Notion connections.
///
/// Every client of one user's connection shares a [`RequestPacer`], so
/// concurrent imports from the same workspace grant stay under
/// Notion's rate limit together. Clones share the pacers: a process builds
/// one and hands clones to each consumer. A pacer outlives its clients while
/// Notion's requested hold lasts, so the next client still waits it out.
pub struct ConnectedNotion<S> {
    service: Arc<S>,
    pacers: Arc<Mutex<HashMap<MacroUserIdStr<'static>, Arc<RequestPacer>>>>,
}

impl<S> Clone for ConnectedNotion<S> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            pacers: self.pacers.clone(),
        }
    }
}

impl<S> ConnectedNotion<S> {
    /// Connections answered by `service`.
    pub fn new(service: Arc<S>) -> Self {
        Self {
            service,
            pacers: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn pacer(&self, user: &MacroUserIdStr<'static>) -> Arc<RequestPacer> {
        let mut pacers = self.pacers.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pacer) = pacers.get(user) {
            return pacer.clone();
        }
        // Forget pacers no client holds and no hold keeps.
        pacers.retain(|_, pacer| Arc::strong_count(pacer) > 1 || !pacer.idle());
        let pacer = Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL));
        pacers.insert(user.clone(), pacer.clone());
        pacer
    }
}

impl<S: ApiConnectionsService> NotionConnections for ConnectedNotion<S> {
    type Api = NotionRestClient<ConnectedTransport<S>>;

    #[tracing::instrument(skip_all, err)]
    async fn for_user(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
    ) -> Result<Option<Self::Api>, NotionError> {
        let app = ConnectorId::parse(NOTION_APP).map_err(|error| NotionError::Transport {
            class: TransportClass::Other,
            report: rootcause::Report::new(error).into_dynamic(),
        })?;
        let Some(handle) = self
            .service
            .connection(
                user,
                &app,
                Actor::Import {
                    job: job.to_owned(),
                },
            )
            .await
            .map_err(transport)?
        else {
            return Ok(None);
        };
        Ok(Some(NotionRestClient::new(
            ConnectedTransport {
                service: self.service.clone(),
                handle,
            },
            self.pacer(user),
        )))
    }
}

fn transport(error: ConnectorsError) -> NotionError {
    NotionError::Transport {
        class: transport_class(&error),
        report: rootcause::Report::new(error).into_dynamic(),
    }
}

/// What the connection can tell about a request that did not complete.
fn transport_class(error: &ConnectorsError) -> TransportClass {
    match error {
        ConnectorsError::NeedsReauth(_) => TransportClass::NeedsReauth,
        ConnectorsError::NotFound(_) => TransportClass::NotConnected,
        ConnectorsError::Internal(report) | ConnectorsError::Upstream { report, .. } => report
            .iter_reports()
            .find_map(|report| {
                report
                    .downcast_current_context::<reqwest::Error>()
                    .or_else(|| {
                        // Pipedream's proxy client reports through anyhow.
                        report
                            .downcast_current_context::<anyhow::Error>()?
                            .chain()
                            .find_map(|cause| cause.downcast_ref::<reqwest::Error>())
                    })
            })
            .map_or(TransportClass::Other, http_class),
        ConnectorsError::UnknownApp(_)
        | ConnectorsError::NonPublicServer(_)
        | ConnectorsError::NotHttps(_)
        | ConnectorsError::SignedInAccountOnly(_)
        | ConnectorsError::ConnectMisconfigured(_)
        | ConnectorsError::EmptyName
        | ConnectorsError::InvalidServerAuth(_)
        | ConnectorsError::OAuthNotSupported
        | ConnectorsError::UnknownConnect
        | ConnectorsError::RefusedConnect(_) => TransportClass::Other,
    }
}

fn http_class(error: &reqwest::Error) -> TransportClass {
    if error.is_timeout() {
        TransportClass::Timeout
    } else if error.is_connect() {
        TransportClass::Connect
    } else if error.is_body() || error.is_decode() {
        TransportClass::Body
    } else {
        TransportClass::Other
    }
}

/// Sends Notion REST requests through one user's Notion connection.
pub struct ConnectedTransport<S> {
    service: Arc<S>,
    handle: ApiHandle,
}

impl<S: ApiConnectionsService> NotionTransport for ConnectedTransport<S> {
    async fn send(&self, read: &NotionRead) -> Result<TransportResponse, NotionError> {
        let headers = HeaderMap::from_iter([
            (
                HeaderName::from_static("notion-version"),
                HeaderValue::from_static(NOTION_VERSION),
            ),
            (CONTENT_TYPE, HeaderValue::from_static("application/json")),
        ]);
        let response = self
            .service
            .call(
                &self.handle,
                ApiRequest {
                    method: read.method(),
                    url: format!("{NOTION_API_URL}{}", read.path_and_query()),
                    headers,
                    body: read.body().cloned(),
                },
            )
            .await
            .map_err(transport)?;
        Ok(TransportResponse {
            status: response.status,
            retry_after: response.retry_after(),
            body: response.body,
        })
    }
}

#[cfg(test)]
mod test;

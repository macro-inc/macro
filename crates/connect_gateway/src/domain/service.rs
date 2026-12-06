//! The gateway's one service: which server answers an app, and a vendor
//! request with its one replay after a 401.

use std::sync::Arc;

use connect_core::domain::{Error, ports::Grants};
use connect_registry::{App, Connector, Status};
use uuid::Uuid;

use super::{
    models::{ForwardBody, McpCall, McpMethod, McpRequest, ProxyError, RefreshRetry, Route},
    negotiation::call_of,
    ports::VendorMcpPort,
};

/// 401: the vendor refused the token.
const UNAUTHORIZED: u16 = 401;

/// Routes an app's MCP traffic, and forwards a user's request to the
/// vendor's MCP server with their grant.
pub struct GatewayService<V> {
    apps: &'static [App],
    grants: Arc<dyn Grants>,
    vendor: V,
}

impl<V: VendorMcpPort> GatewayService<V> {
    /// Over the apps, the users' grants and a client for vendors' servers.
    pub fn new(apps: &'static [App], grants: Arc<dyn Grants>, vendor: V) -> Self {
        Self {
            apps,
            grants,
            vendor,
        }
    }

    /// Connect serves a live app whose connector is an API; the vendor
    /// serves every other.
    pub fn route(&self, app_id: &str) -> Route {
        let api_connector = self.apps.iter().any(|app| {
            app.id.as_str() == app_id
                && app.status == Status::Live
                && app.connector == Connector::Api
        });
        if api_connector {
            Route::ApiConnector
        } else {
            Route::Vendor
        }
    }

    /// The vendor MCP server's URL for the user's connection to `app_id`.
    pub async fn mcp_url(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<String, Error> {
        self.grants.mcp_url(customer_id, user_id, app_id).await
    }

    /// Sends `request` to `url` with the user's grant. On a 401, other than
    /// to a DELETE, asks for a fresh grant and sends a replayable body once
    /// more. Records the request's JSON-RPC method, the vendor's final
    /// status and [`RefreshRetry`] on the current (`connect.mcp.proxy`)
    /// span, and a `tools/call`'s tool for the connect funnel on every
    /// outcome.
    pub async fn proxy(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        url: &str,
        request: McpRequest<V::Forwarded, V::Stream>,
    ) -> Result<V::Answer, ProxyError> {
        let span = tracing::Span::current();
        let McpRequest {
            method,
            forwarded,
            body,
        } = request;
        let replay = match &body {
            ForwardBody::Replayable(bytes) => Some(bytes.clone()),
            ForwardBody::Streaming(_) => None,
        };
        let call = match (&method, &replay) {
            (McpMethod::Post, Some(bytes)) => call_of(bytes),
            _ => McpCall::default(),
        };
        if let Some(rpc_method) = &call.method {
            span.record("method", rpc_method.as_str());
        }
        let mut token = self
            .grants
            .mcp_grant(customer_id, user_id, app_id)
            .await
            .map_err(ProxyError::Domain)?;
        // Ending a session is not worth a token: a vendor that refuses DELETE
        // with 401 (Coda does) would otherwise cost a refresh, and a 502, for
        // every session a client closes. Its answer goes back as it is.
        let ending_session = method == McpMethod::Delete;
        let mut retried = false;
        let mut body = Some(body);
        loop {
            let Some(next) = body.take() else {
                return Err(ProxyError::NothingToReplay);
            };
            let attempt = if retried { 2 } else { 1 };
            let answer = match self
                .vendor
                .send(&forwarded, url, &token.access_token, next, attempt)
                .await
            {
                Ok(answer) => answer,
                Err(_) => {
                    span.record("refresh_retry", <&str>::from(RefreshRetry::VendorError));
                    self.record(customer_id, user_id, app_id, &call, false)
                        .await;
                    return Err(ProxyError::VendorUnreachable);
                }
            };
            let status = V::status(&answer);
            if status == UNAUTHORIZED && !ending_session {
                let recovered = self
                    .grants
                    .recover_vendor_unauthorized(
                        customer_id,
                        user_id,
                        app_id,
                        &token.access_token,
                        replay.is_some(),
                        retried,
                    )
                    .await;
                match recovered {
                    Ok(Some(grant)) => {
                        retried = true;
                        token = grant;
                        body = replay.clone().map(ForwardBody::Replayable);
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        span.record("vendor_status", status);
                        let retry = if retried {
                            RefreshRetry::SecondUnauthorized
                        } else {
                            RefreshRetry::RefreshFailed
                        };
                        span.record("refresh_retry", <&str>::from(retry));
                        self.record(customer_id, user_id, app_id, &call, false)
                            .await;
                        return Err(ProxyError::Domain(error));
                    }
                }
            }
            span.record("vendor_status", status);
            let retry = if retried {
                RefreshRetry::Success
            } else if !ending_session && status == UNAUTHORIZED {
                RefreshRetry::BodyTooLarge
            } else {
                RefreshRetry::None
            };
            span.record("refresh_retry", <&str>::from(retry));
            self.record(
                customer_id,
                user_id,
                app_id,
                &call,
                (200..300).contains(&status),
            )
            .await;
            return Ok(answer);
        }
    }

    /// Records a `tools/call`'s tool for the connect funnel, on every
    /// outcome: the vendor's answer, no answer, or a failed refresh.
    async fn record(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        call: &McpCall,
        ok: bool,
    ) {
        if let Some(tool) = &call.tool {
            self.grants
                .record_tool_call(customer_id, user_id, app_id, tool, ok)
                .await;
        }
    }
}

#[cfg(test)]
mod test;

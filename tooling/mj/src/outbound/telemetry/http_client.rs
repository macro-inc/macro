//! The SDK's HTTP client trait over ureq's blocking agent: the export's
//! future is ready when it is first polled, so no async runtime is needed.
//!
//! The client owns the request headers. The SDK adds any from
//! `OTEL_EXPORTER_OTLP_*HEADERS` in the environment, which belong to whatever
//! else the shell exports to; they are dropped here, so neither a stray key
//! reaches the collector nor another token replaces mj's.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bytes::Bytes;
use http::header::{AUTHORIZATION, CONTENT_ENCODING, CONTENT_TYPE, HeaderValue};
use http::{Request, Response, StatusCode};
use opentelemetry_http::{HttpClient, HttpError};

#[derive(Clone)]
pub struct UreqClient {
    agent: ureq::Agent,
    /// `Bearer <token>`; marked sensitive, so `http` never prints it.
    authorization: Option<HeaderValue>,
    /// Set when the collector refused the token (401 or 403).
    rejected: Arc<AtomicBool>,
}

impl std::fmt::Debug for UreqClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("UreqClient")
    }
}

impl UreqClient {
    pub fn new(agent: ureq::Agent, token: Option<&str>) -> UreqClient {
        let authorization = token
            .and_then(|token| HeaderValue::from_str(&format!("Bearer {token}")).ok())
            .map(|mut value| {
                value.set_sensitive(true);
                value
            });
        UreqClient {
            agent,
            authorization,
            rejected: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Whether the collector refused the token since this client was made.
    pub fn token_rejected(&self) -> bool {
        self.rejected.load(Ordering::Relaxed)
    }
}

#[async_trait::async_trait]
impl HttpClient for UreqClient {
    async fn send_bytes(&self, request: Request<Bytes>) -> Result<Response<Bytes>, HttpError> {
        let (mut parts, body) = request.into_parts();
        parts
            .headers
            .retain(|name, _| name == CONTENT_TYPE || name == CONTENT_ENCODING);
        if let Some(authorization) = &self.authorization {
            parts.headers.insert(AUTHORIZATION, authorization.clone());
        }

        let result = self.agent.run(Request::from_parts(parts, body.to_vec()));
        if let Err(ureq::Error::StatusCode(code)) = &result
            && (*code == StatusCode::UNAUTHORIZED.as_u16()
                || *code == StatusCode::FORBIDDEN.as_u16())
        {
            self.rejected.store(true, Ordering::Relaxed);
        }
        let mut response = result?;
        let status = response.status();
        let body = response.body_mut().read_to_vec()?;
        Ok(Response::builder().status(status).body(Bytes::from(body))?)
    }
}

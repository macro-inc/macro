//! Autodesk Platform Services (APS) for the `autodesk` API connector: the
//! Data Management API's reads and OSS's signed downloads, with the user's
//! token. Answers come back as APS sent them; what a status or a body means
//! is the connector's to decide.
//! <https://aps.autodesk.com/en/docs/data/v2/reference/http/>

use std::time::Duration;

use bytes::Bytes;
use futures::StreamExt as _;
use reqwest::{StatusCode, header};
use url::Url;

use super::google_drive::{Download, with_path};
use connect_core::outbound::{vendor, vendor::retry_transient};

const BASE_URL: &str = "https://developer.api.autodesk.com";

/// An APS answer: its status, its Retry-After, and its body, unread.
#[derive(Debug)]
pub struct ApsAnswer {
    pub status: u16,
    pub retry_after: Option<String>,
    pub body: Vec<u8>,
}

/// An APS call that didn't succeed.
#[derive(Debug)]
pub enum ApsError {
    /// APS answered with something other than a 2xx.
    Refused(ApsAnswer),
    /// Nothing came back, or the body broke off. `transient` unless the
    /// request couldn't even be built.
    Unreachable { transient: bool },
}

impl ApsError {
    /// Sent again: no answer, or APS failing. A rate limit isn't, since its
    /// Retry-After outlasts any retry here; nor is a refusal.
    fn is_transient(&self) -> bool {
        match self {
            Self::Refused(answer) => answer.status >= 500,
            Self::Unreachable { transient } => *transient,
        }
    }

    fn of_transport(error: &reqwest::Error) -> Self {
        Self::Unreachable {
            transient: vendor::of_transport(error).is_transient(),
        }
    }
}

#[derive(Clone)]
pub struct AutodeskApi {
    http: reqwest::Client,
    base_url: Url,
}

impl AutodeskApi {
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with_base_url(Url::parse(BASE_URL).expect("static URL"))
    }

    /// APS on another host: what the vendor mock and tests serve. Paths stay
    /// APS's (`/project/v1/...`, `/data/v1/...`, `/oss/v2/...`).
    pub fn with_base_url(base_url: Url) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(60))
            .user_agent(connect_core::outbound::USER_AGENT)
            // A signed S3 URL is fetched as given; nothing redirects it.
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { http, base_url })
    }

    /// The origin calls go to: a signed URL elsewhere must be HTTPS.
    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    /// A GET of `segments` (each percent-encoded on its own, so an id can't
    /// walk to another path), sent again while APS fails. A 2xx's body.
    pub async fn get(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<ApsAnswer, ApsError> {
        retry_transient(
            || self.get_once(token, segments, query),
            ApsError::is_transient,
        )
        .await
        .0
    }

    async fn get_once(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<ApsAnswer, ApsError> {
        let url = with_path(&self.base_url, &[], segments, query);
        let response = self
            .http
            .get(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|error| ApsError::of_transport(&error))?;
        let status = response.status();
        let retry_after = (status == StatusCode::TOO_MANY_REQUESTS)
            .then(|| response.headers().get(header::RETRY_AFTER))
            .flatten()
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = response
            .bytes()
            .await
            .map_err(|error| ApsError::of_transport(&error))?
            .to_vec();
        let answer = ApsAnswer {
            status: status.as_u16(),
            retry_after,
            body,
        };
        if status.is_success() {
            Ok(answer)
        } else {
            Err(ApsError::Refused(answer))
        }
    }

    /// Reads up to `limit` bytes from a signed OSS URL. The URL carries its
    /// own signature: no Authorization header goes with it.
    pub async fn fetch_signed(&self, url: Url, limit: usize) -> Result<Download, ApsError> {
        retry_transient(
            || self.fetch_signed_once(url.clone(), limit),
            ApsError::is_transient,
        )
        .await
        .0
    }

    async fn fetch_signed_once(&self, url: Url, limit: usize) -> Result<Download, ApsError> {
        let transport = |error: reqwest::Error| ApsError::of_transport(&error);
        let response = self.http.get(url).send().await.map_err(transport)?;
        let status = response.status();
        if !status.is_success() {
            return Err(ApsError::Refused(ApsAnswer {
                status: status.as_u16(),
                retry_after: None,
                body: Vec::new(),
            }));
        }
        let mut stream = response.bytes_stream();
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk: Bytes = chunk.map_err(transport)?;
            let room = limit - bytes.len();
            if chunk.len() > room {
                bytes.extend_from_slice(&chunk[..room]);
                return Ok(Download {
                    bytes,
                    truncated: true,
                });
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(Download {
            bytes,
            truncated: false,
        })
    }
}

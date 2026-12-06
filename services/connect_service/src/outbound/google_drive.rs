//! Google's regular Drive and Docs REST APIs, for the `google_drive` API connector.

use std::time::Duration;

use bytes::Bytes;
use futures::StreamExt as _;
use reqwest::{Method, RequestBuilder, StatusCode, header};
use serde_json::Value;
use url::Url;
use uuid::Uuid;

use super::vendor::{self, VendorFailure, retry_transient};

const BASE_URL: &str = "https://www.googleapis.com";
const DOCS_BASE_URL: &str = "https://docs.googleapis.com";

const DRIVE: &str = "Google Drive API";
const DOCS: &str = "Google Docs API";

/// A Drive or Docs API call that didn't work. `service` names which, for the
/// message a caller reads.
#[derive(Debug)]
pub enum DriveError {
    /// The access token was rejected; refresh it and call again.
    Unauthorized,
    /// Google answered with an error, in its own words.
    Api {
        service: &'static str,
        status: u16,
        message: String,
    },
    /// Google never answered, or answered with something unreadable.
    Transport {
        service: &'static str,
        failure: VendorFailure,
    },
}

/// Drive didn't answer, or answered with something unreadable.
pub const TRANSPORT: DriveError = DriveError::Transport {
    service: DRIVE,
    failure: VendorFailure::Transient,
};

impl DriveError {
    /// What the failure means. A stale token is final here: the connector
    /// refreshes it and calls again, rather than resending the same token.
    pub fn failure(&self) -> VendorFailure {
        match self {
            Self::Unauthorized => VendorFailure::Final,
            // Slack refuses with a 200 and `ok: false`.
            Self::Api { status, .. } => {
                VendorFailure::of_status(*status).unwrap_or(VendorFailure::Final)
            }
            Self::Transport { failure, .. } => *failure,
        }
    }

    pub(super) fn transport(service: &'static str, error: &reqwest::Error) -> Self {
        Self::Transport {
            service,
            failure: vendor::of_transport(error),
        }
    }
}

/// Bytes read from Drive, stopping at a caller's limit.
pub struct Download {
    pub bytes: Vec<u8>,
    pub truncated: bool,
}

#[derive(Clone)]
pub struct GoogleDriveApi {
    http: reqwest::Client,
    base_url: Url,
    docs_base_url: Url,
}

impl GoogleDriveApi {
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with_base_urls(
            Url::parse(BASE_URL).expect("static URL"),
            Url::parse(DOCS_BASE_URL).expect("static URL"),
        )
    }

    /// One server for Drive and Docs, as the local vendor mock serves them.
    pub fn with_base_url(base_url: Url) -> Result<Self, reqwest::Error> {
        Self::with_base_urls(base_url.clone(), base_url)
    }

    fn with_base_urls(base_url: Url, docs_base_url: Url) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(120))
            .user_agent(super::USER_AGENT)
            .build()?;
        Ok(Self {
            http,
            base_url,
            docs_base_url,
        })
    }

    fn request(
        &self,
        method: Method,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> RequestBuilder {
        self.http
            .request(
                method,
                with_path(&self.base_url, &["drive", "v3"], segments, query),
            )
            .bearer_auth(token)
    }

    pub async fn get_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<Value, DriveError> {
        json_read(|| self.request(Method::GET, token, segments, query), DRIVE).await
    }

    pub async fn post_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, DriveError> {
        json_body(
            self.request(Method::POST, token, segments, query)
                .json(body),
            DRIVE,
        )
        .await
    }

    pub async fn patch_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, DriveError> {
        json_body(
            self.request(Method::PATCH, token, segments, query)
                .json(body),
            DRIVE,
        )
        .await
    }

    /// Docs' `documents.batchUpdate`, on the Docs API's own host.
    pub async fn docs_batch_update(
        &self,
        token: &str,
        document_id: &str,
        body: &Value,
    ) -> Result<Value, DriveError> {
        let segment = format!("{document_id}:batchUpdate");
        json_body(
            self.http
                .post(with_path(
                    &self.docs_base_url,
                    &["v1", "documents"],
                    &[&segment],
                    &[],
                ))
                .bearer_auth(token)
                .json(body),
            DOCS,
        )
        .await
    }

    pub async fn delete(&self, token: &str, segments: &[&str]) -> Result<(), DriveError> {
        let response = self
            .request(
                Method::DELETE,
                token,
                segments,
                &[("supportsAllDrives", "true")],
            )
            .send()
            .await
            .map_err(|error| DriveError::transport(DRIVE, &error))?;
        checked(response, DRIVE).await.map(|_| ())
    }

    /// Reads up to `limit` bytes of a media or export response, from the
    /// start again while Drive fails.
    pub async fn download(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        limit: usize,
    ) -> Result<Download, DriveError> {
        retry_transient(
            || self.download_once(token, segments, query, limit),
            is_transient,
        )
        .await
        .0
    }

    async fn download_once(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        limit: usize,
    ) -> Result<Download, DriveError> {
        let transport = |error: reqwest::Error| DriveError::transport(DRIVE, &error);
        let response = self
            .request(Method::GET, token, segments, query)
            .send()
            .await
            .map_err(transport)?;
        let mut stream = checked(response, DRIVE).await?.bytes_stream();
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

    /// `files.create` with content, as one `multipart/related` request.
    pub async fn upload(
        &self,
        token: &str,
        query: &[(&str, &str)],
        metadata: &Value,
        content_type: &str,
        content: &[u8],
    ) -> Result<Value, DriveError> {
        self.multipart(
            Method::POST,
            token,
            &["files"],
            query,
            metadata,
            (content_type, content),
        )
        .await
    }

    /// `files.update` with content, as one `multipart/related` request.
    pub async fn update_content(
        &self,
        token: &str,
        file_id: &str,
        query: &[(&str, &str)],
        metadata: &Value,
        content_type: &str,
        content: &[u8],
    ) -> Result<Value, DriveError> {
        self.multipart(
            Method::PATCH,
            token,
            &["files", file_id],
            query,
            metadata,
            (content_type, content),
        )
        .await
    }

    async fn multipart(
        &self,
        method: Method,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        metadata: &Value,
        (content_type, content): (&str, &[u8]),
    ) -> Result<Value, DriveError> {
        let boundary = format!("connect-{}", Uuid::new_v4().simple());
        let mut body = format!(
            "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n--{boundary}\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(content);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let mut pairs = vec![("uploadType", "multipart")];
        pairs.extend_from_slice(query);
        json_body(
            self.http
                .request(
                    method,
                    with_path(&self.base_url, &["upload", "drive", "v3"], segments, &pairs),
                )
                .bearer_auth(token)
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/related; boundary={boundary}"),
                )
                .body(body),
            DRIVE,
        )
        .await
    }
}

/// Segments go through the URL encoder, so a file id from a tool call can't
/// walk to another path.
pub(super) fn with_path(
    base: &Url,
    root: &[&str],
    segments: &[&str],
    query: &[(&str, &str)],
) -> Url {
    let mut url = base.clone();
    url.path_segments_mut()
        .expect("https base URL")
        .pop_if_empty()
        .extend(root)
        .extend(segments);
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    url
}

/// Whether a read is sent again. A rate limit isn't: Google's quota windows
/// outlast any retry here, so the caller hears it and tries again itself.
fn is_transient(error: &DriveError) -> bool {
    error.failure().is_transient() && !matches!(error, DriveError::Api { status: 429, .. })
}

/// [`json_body`] for a read, sent again while Google fails: a read is safe
/// to repeat. A write is sent once.
pub(super) async fn json_read(
    request: impl Fn() -> RequestBuilder,
    service: &'static str,
) -> Result<Value, DriveError> {
    retry_transient(|| json_body(request(), service), is_transient)
        .await
        .0
}

pub(super) async fn json_body(
    request: RequestBuilder,
    service: &'static str,
) -> Result<Value, DriveError> {
    let transport = |error: reqwest::Error| DriveError::transport(service, &error);
    let response = request.send().await.map_err(transport)?;
    checked(response, service)
        .await?
        .json()
        .await
        .map_err(transport)
}

pub(super) async fn checked(
    response: reqwest::Response,
    service: &'static str,
) -> Result<reqwest::Response, DriveError> {
    if vendor::of_response(&response).is_none() {
        return Ok(response);
    }
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        return Err(DriveError::Unauthorized);
    }
    let body: Value = response.json().await.unwrap_or(Value::Null);
    let message = body["error"]["message"]
        .as_str()
        .unwrap_or("no message")
        .to_owned();
    Err(DriveError::Api {
        service,
        status: status.as_u16(),
        message,
    })
}

#[cfg(test)]
mod test {
    use super::GoogleDriveApi;

    #[test]
    fn docs_calls_go_to_the_docs_host() {
        let api = GoogleDriveApi::new().unwrap();
        assert_eq!(api.docs_base_url.as_str(), "https://docs.googleapis.com/");
        assert_eq!(api.base_url.as_str(), "https://www.googleapis.com/");
    }
}

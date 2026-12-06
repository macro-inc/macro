//! Google's regular Drive and Docs REST APIs, for the `google_drive` API connector.

use std::time::Duration;

use bytes::Bytes;
use futures::StreamExt as _;
use reqwest::{Method, RequestBuilder, header};
use serde_json::Value;
use tracing::field::Empty;
use url::Url;
use uuid::Uuid;

use super::rest::{
    checked, finished, is_transient, json_body, json_read, once, send, transport_error, with_path,
};
use crate::domain::{
    models::{Download, RestError},
    ports::DriveApi,
};
use connect_core::outbound::vendor::retry_transient;

const BASE_URL: &str = "https://www.googleapis.com";
const DOCS_BASE_URL: &str = "https://docs.googleapis.com";

const DRIVE: &str = "Google Drive API";
const DOCS: &str = "Google Docs API";

/// The `google_drive` connector's client for Drive and Docs.
#[derive(Clone)]
pub struct GoogleDriveApi {
    http: reqwest::Client,
    base_url: Url,
    docs_base_url: Url,
}

impl GoogleDriveApi {
    /// Google's own hosts.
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
            .user_agent(connect_core::outbound::USER_AGENT)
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
    ) -> Result<RequestBuilder, RestError> {
        let url = with_path(&self.base_url, &["drive", "v3"], segments, query, DRIVE)?;
        Ok(self.http.request(method, url).bearer_auth(token))
    }

    async fn download_once(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        limit: usize,
    ) -> Result<Download, RestError> {
        let transport = |error: reqwest::Error| transport_error(DRIVE, &error);
        let response = send(self.request(Method::GET, token, segments, query)?)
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

    async fn multipart(
        &self,
        method: Method,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        metadata: &Value,
        (content_type, content): (&str, &[u8]),
    ) -> Result<Value, RestError> {
        let boundary = format!("connect-{}", Uuid::new_v4().simple());
        let mut body = format!(
            "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n--{boundary}\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(content);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let mut pairs = vec![("uploadType", "multipart")];
        pairs.extend_from_slice(query);
        let url = with_path(
            &self.base_url,
            &["upload", "drive", "v3"],
            segments,
            &pairs,
            DRIVE,
        )?;
        json_body(
            self.http
                .request(method, url)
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

#[async_trait::async_trait]
impl DriveApi for GoogleDriveApi {
    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = DRIVE, method = "GET", attempts = Empty, outcome = Empty))]
    async fn get_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<Value, RestError> {
        finished(json_read(|| self.request(Method::GET, token, segments, query), DRIVE).await)
    }

    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = DRIVE, method = "POST", attempts = Empty, outcome = Empty))]
    async fn post_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, RestError> {
        finished(once(
            async {
                let request = self.request(Method::POST, token, segments, query)?;
                json_body(request.json(body), DRIVE).await
            }
            .await,
        ))
    }

    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = DRIVE, method = "PATCH", attempts = Empty, outcome = Empty))]
    async fn patch_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, RestError> {
        finished(once(
            async {
                let request = self.request(Method::PATCH, token, segments, query)?;
                json_body(request.json(body), DRIVE).await
            }
            .await,
        ))
    }

    /// Docs' `documents.batchUpdate`, on the Docs API's own host.
    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = DOCS, method = "POST", attempts = Empty, outcome = Empty))]
    async fn docs_batch_update(
        &self,
        token: &str,
        document_id: &str,
        body: &Value,
    ) -> Result<Value, RestError> {
        let segment = format!("{document_id}:batchUpdate");
        finished(once(
            async {
                let url = with_path(
                    &self.docs_base_url,
                    &["v1", "documents"],
                    &[&segment],
                    &[],
                    DOCS,
                )?;
                json_body(self.http.post(url).bearer_auth(token).json(body), DOCS).await
            }
            .await,
        ))
    }

    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = DRIVE, method = "DELETE", attempts = Empty, outcome = Empty))]
    async fn delete(&self, token: &str, segments: &[&str]) -> Result<(), RestError> {
        finished(once(
            async {
                let request = self.request(
                    Method::DELETE,
                    token,
                    segments,
                    &[("supportsAllDrives", "true")],
                )?;
                let response = send(request)
                    .await
                    .map_err(|error| transport_error(DRIVE, &error))?;
                checked(response, DRIVE).await.map(|_| ())
            }
            .await,
        ))
    }

    /// Reads up to `limit` bytes of a media or export response, from the
    /// start again while Drive fails.
    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = DRIVE, method = "GET", attempts = Empty, outcome = Empty))]
    async fn download(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        limit: usize,
    ) -> Result<Download, RestError> {
        finished(
            retry_transient(
                || self.download_once(token, segments, query, limit),
                is_transient,
            )
            .await,
        )
    }

    /// `files.create` with content, as one `multipart/related` request.
    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = DRIVE, method = "POST", attempts = Empty, outcome = Empty))]
    async fn upload(
        &self,
        token: &str,
        query: &[(&str, &str)],
        metadata: &Value,
        content_type: &str,
        content: &[u8],
    ) -> Result<Value, RestError> {
        finished(once(
            self.multipart(
                Method::POST,
                token,
                &["files"],
                query,
                metadata,
                (content_type, content),
            )
            .await,
        ))
    }

    /// `files.update` with content, as one `multipart/related` request.
    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = DRIVE, method = "PATCH", attempts = Empty, outcome = Empty))]
    async fn update_content(
        &self,
        token: &str,
        file_id: &str,
        query: &[(&str, &str)],
        metadata: &Value,
        content_type: &str,
        content: &[u8],
    ) -> Result<Value, RestError> {
        finished(once(
            self.multipart(
                Method::PATCH,
                token,
                &["files", file_id],
                query,
                metadata,
                (content_type, content),
            )
            .await,
        ))
    }
}

#[cfg(test)]
mod test;

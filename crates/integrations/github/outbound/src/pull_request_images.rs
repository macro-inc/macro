//! Read a pull request's images with a repository-scoped App token.
//!
//! GitHub serves a private repository's attachments only to signed-in people with access, and
//! no API returns an attachment by its Markdown URL. The HTML GitHub renders for a body names
//! each attachment by a signed URL that works for about five minutes, so each read asks for the
//! one body's HTML, then downloads the image from that URL. A file committed to the repository
//! is read from the contents API instead. Neither the token nor a signed URL leaves this adapter.

use std::time::Duration;

use github_pull_requests_core::models::{
    GITHUB_PULL_REQUEST_IMAGE_TYPES, GITHUB_SIGNED_ATTACHMENT_HOST, GithubAttachmentId,
    GithubPullRequestImage, GithubPullRequestImageError, GithubRepositoryFile, PullRequestBody,
    PullRequestRef, RepositorySlug, signed_attachment_url,
};
use github_pull_requests_core::ports::GithubPullRequestImageReader;
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::{StatusCode, header::CONTENT_TYPE, redirect::Policy};
use serde::Deserialize;
use upstream_error::{UpstreamError, UpstreamFailure};

use github_core::models::GithubError;
use github_core::ports::{GithubSyncClient, GithubSyncRepo};
use github_core::service::InstallationTokenService;

use crate::throttling::throttling;

#[cfg(test)]
mod test;

const GITHUB_API_BASE_URL: &str = "https://api.github.com";
const GITHUB: &str = "GitHub";
const USER_AGENT: &str = "Macro-Pull-Request-Images";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Larger images are refused rather than held in memory.
pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;

/// GitHub REST adapter for a pull request's images.
pub struct GithubPullRequestImageClient<Installations, Client> {
    tokens: InstallationTokenService<Installations, Client>,
    api: reqwest::Client,
    signed: reqwest::Client,
    api_base_url: String,
    signed_origin: String,
}

impl<Installations: GithubSyncRepo, Client: GithubSyncClient>
    GithubPullRequestImageClient<Installations, Client>
{
    /// Mint repository-scoped tokens through `tokens`.
    pub fn new(tokens: InstallationTokenService<Installations, Client>) -> Self {
        Self::with_origins(
            tokens,
            GITHUB_API_BASE_URL.to_owned(),
            format!("https://{GITHUB_SIGNED_ATTACHMENT_HOST}"),
        )
    }

    /// Use other API and signed-attachment origins for adapter tests.
    pub fn with_origins(
        tokens: InstallationTokenService<Installations, Client>,
        api_base_url: String,
        signed_origin: String,
    ) -> Self {
        Self {
            tokens,
            // The API redirects a renamed or transferred repository to its new name.
            api: reqwest::Client::builder()
                .timeout(REQUEST_TIMEOUT)
                .build()
                .expect("GitHub API HTTP client"),
            // A signed URL answers with the image itself; a redirect would lead somewhere the
            // URL check never saw.
            signed: reqwest::Client::builder()
                .timeout(REQUEST_TIMEOUT)
                .redirect(Policy::none())
                .build()
                .expect("GitHub attachment HTTP client"),
            api_base_url,
            signed_origin,
        }
    }

    /// The HTML GitHub renders for `body`.
    #[tracing::instrument(
        name = "github.pull_request_image.body_html",
        skip_all,
        fields(body = body.kind(), status = tracing::field::Empty)
    )]
    async fn body_html(
        &self,
        token: &str,
        pull_request: &PullRequestRef,
        body: PullRequestBody,
    ) -> Result<String, GithubPullRequestImageError> {
        let repository = format!(
            "{}/repos/{}/{}",
            self.api_base_url, pull_request.repository.owner, pull_request.repository.name
        );
        let url = match body {
            PullRequestBody::Description => format!("{repository}/pulls/{}", pull_request.number),
            PullRequestBody::IssueComment(id) => format!("{repository}/issues/comments/{id}"),
            PullRequestBody::ReviewComment(id) => format!("{repository}/pulls/comments/{id}"),
            PullRequestBody::Review(id) => {
                format!("{repository}/pulls/{}/reviews/{id}", pull_request.number)
            }
        };
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .api
            .get(url)
            .headers(headers)
            .bearer_auth(token)
            .header("Accept", html_media_type(body))
            .header("User-Agent", USER_AGENT)
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(transport_error)?;
        let status = response.status();
        tracing::Span::current().record("status", status.as_u16());
        let headers = response.headers().clone();
        let text = response.text().await.map_err(transport_error)?;
        if !status.is_success() {
            return Err(status_error(status, &headers, &text));
        }

        #[derive(Deserialize)]
        struct RenderedBody {
            body_html: Option<String>,
        }
        let rendered: RenderedBody =
            serde_json::from_str(&text).map_err(|_| upstream(UpstreamFailure::InvalidResponse))?;
        Ok(rendered.body_html.unwrap_or_default())
    }

    /// The image at `signed_url`, an attachment URL GitHub signed.
    #[tracing::instrument(
        name = "github.pull_request_image.download",
        skip_all,
        fields(
            status = tracing::field::Empty,
            content_type = tracing::field::Empty,
            bytes = tracing::field::Empty
        )
    )]
    async fn download(
        &self,
        signed_url: &str,
    ) -> Result<GithubPullRequestImage, GithubPullRequestImageError> {
        let response = self
            .signed
            .get(signed_url)
            .header("User-Agent", USER_AGENT)
            .send()
            .await
            .map_err(transport_error)?;
        let status = response.status();
        let span = tracing::Span::current();
        span.record("status", status.as_u16());
        if !status.is_success() {
            let headers = response.headers().clone();
            return Err(status_error(status, &headers, ""));
        }

        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                GITHUB_PULL_REQUEST_IMAGE_TYPES
                    .iter()
                    .copied()
                    .find(|allowed| value.eq_ignore_ascii_case(allowed))
            })
            .ok_or(GithubPullRequestImageError::Unsupported)?;
        span.record("content_type", content_type);
        image_bytes(response, content_type).await
    }

    /// The raw bytes of `file` at its ref, read with `token`.
    #[tracing::instrument(
        name = "github.pull_request_image.repository_file",
        skip_all,
        fields(
            content_type = content_type,
            status = tracing::field::Empty,
            bytes = tracing::field::Empty
        )
    )]
    async fn file_contents(
        &self,
        token: &str,
        file: &GithubRepositoryFile,
        content_type: &'static str,
    ) -> Result<GithubPullRequestImage, GithubPullRequestImageError> {
        // The path stays percent-encoded as the link wrote it; the ref is plain by construction.
        let url = format!(
            "{}/repos/{}/{}/contents/{}",
            self.api_base_url, file.repository.owner, file.repository.name, file.path
        );
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .api
            .get(url)
            .query(&[("ref", file.git_ref.as_str())])
            .headers(headers)
            .bearer_auth(token)
            .header("Accept", "application/vnd.github.raw+json")
            .header("User-Agent", USER_AGENT)
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(transport_error)?;
        let status = response.status();
        tracing::Span::current().record("status", status.as_u16());
        if !status.is_success() {
            let headers = response.headers().clone();
            let text = response.text().await.map_err(transport_error)?;
            return Err(status_error(status, &headers, &text));
        }

        image_bytes(response, content_type).await
    }

    /// A token for `repository` with `permissions`, valid because `user` may reach it.
    async fn token(
        &self,
        user: &MacroUserIdStr<'static>,
        repository: &RepositorySlug,
        permissions: &[(&str, &str)],
    ) -> Result<String, GithubPullRequestImageError> {
        self.tokens
            .for_repository(user, &repository.owner, &repository.name, permissions)
            .await
            .map(|token| token.token)
            .map_err(|error| match error {
                GithubError::RepositoryUnavailable => GithubPullRequestImageError::Unavailable,
                GithubError::Upstream(error) => GithubPullRequestImageError::Upstream(error),
                other => {
                    GithubPullRequestImageError::Other(anyhow::anyhow!("github token: {other}"))
                }
            })
    }
}

/// The body of a successful image `response`, served as `content_type`, unless it is larger than
/// [`MAX_IMAGE_BYTES`].
async fn image_bytes(
    mut response: reqwest::Response,
    content_type: &'static str,
) -> Result<GithubPullRequestImage, GithubPullRequestImageError> {
    if response
        .content_length()
        .is_some_and(|length| length > MAX_IMAGE_BYTES as u64)
    {
        return Err(GithubPullRequestImageError::Unsupported);
    }

    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
        if bytes.len() + chunk.len() > MAX_IMAGE_BYTES {
            return Err(GithubPullRequestImageError::Unsupported);
        }
        bytes.extend_from_slice(&chunk);
    }
    tracing::Span::current().record("bytes", bytes.len());
    Ok(GithubPullRequestImage {
        content_type,
        bytes,
    })
}

impl<Installations: GithubSyncRepo, Client: GithubSyncClient> GithubPullRequestImageReader
    for GithubPullRequestImageClient<Installations, Client>
{
    #[tracing::instrument(
        name = "github.pull_request_image.read",
        skip_all,
        fields(
            repository = %pull_request.repository,
            number = %pull_request.number,
            body = body.kind(),
            attachment_id = %attachment
        )
    )]
    async fn read(
        &self,
        user: &MacroUserIdStr<'static>,
        pull_request: &PullRequestRef,
        body: PullRequestBody,
        attachment: GithubAttachmentId,
    ) -> Result<GithubPullRequestImage, GithubPullRequestImageError> {
        let token = self
            .token(user, &pull_request.repository, read_permissions(body))
            .await?;
        let html = self.body_html(&token, pull_request, body).await?;
        let signed_url = signed_attachment_url(&html, attachment)
            .and_then(|url| self.on_signed_origin(&url))
            .ok_or(GithubPullRequestImageError::NotFound)?;
        self.download(&signed_url).await
    }

    #[tracing::instrument(
        name = "github.pull_request_image.read_repository_file",
        skip_all,
        fields(repository = %file.repository)
    )]
    async fn read_repository_file(
        &self,
        user: &MacroUserIdStr<'static>,
        file: &GithubRepositoryFile,
        content_type: &'static str,
    ) -> Result<GithubPullRequestImage, GithubPullRequestImageError> {
        let token = self
            .token(user, &file.repository, &[("contents", "read")])
            .await?;
        self.file_contents(&token, file, content_type).await
    }
}

impl<Installations, Client> GithubPullRequestImageClient<Installations, Client> {
    /// `url` moved onto the configured signed-attachment origin, which is GitHub's own except in
    /// adapter tests.
    fn on_signed_origin(&self, url: &str) -> Option<String> {
        let path = url.strip_prefix(&format!("https://{GITHUB_SIGNED_ATTACHMENT_HOST}"))?;
        Some(format!("{}{path}", self.signed_origin))
    }
}

/// The media type that asks for `body`'s rendered HTML: review comments are commit comments to
/// the API.
fn html_media_type(body: PullRequestBody) -> &'static str {
    match body {
        PullRequestBody::ReviewComment(_) => "application/vnd.github-commitcomment.html+json",
        PullRequestBody::Description
        | PullRequestBody::IssueComment(_)
        | PullRequestBody::Review(_) => "application/vnd.github.html+json",
    }
}

/// The least a body's HTML needs: conversation comments are issue comments; the description,
/// review comments and reviews belong to the pull request.
fn read_permissions(body: PullRequestBody) -> &'static [(&'static str, &'static str)] {
    match body {
        PullRequestBody::IssueComment(_) => &[("issues", "read")],
        PullRequestBody::Description
        | PullRequestBody::ReviewComment(_)
        | PullRequestBody::Review(_) => &[("pull_requests", "read")],
    }
}

fn upstream(failure: UpstreamFailure) -> GithubPullRequestImageError {
    GithubPullRequestImageError::Upstream(UpstreamError {
        service: GITHUB,
        failure,
    })
}

fn transport_error(error: reqwest::Error) -> GithubPullRequestImageError {
    // The URL can be a signed attachment URL or a private file's path, which must not reach the
    // logs.
    let error = error.without_url();
    tracing::error!(error = ?error, "request to github failed");
    upstream(UpstreamFailure::from_transport(&error))
}

fn status_error(
    status: StatusCode,
    headers: &reqwest::header::HeaderMap,
    body: &str,
) -> GithubPullRequestImageError {
    if let Some(failure) =
        throttling(status, headers, body).or_else(|| UpstreamFailure::from_status(status, headers))
    {
        return upstream(failure);
    }
    match status {
        StatusCode::NOT_FOUND | StatusCode::GONE => GithubPullRequestImageError::NotFound,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            GithubPullRequestImageError::Unavailable
        }
        other => GithubPullRequestImageError::Other(anyhow::anyhow!("github answered {other}")),
    }
}

//! The preview use cases: ask for a render when a version is saved, render
//! what is due, and serve the stored picture.

use std::time::Duration;

use chrono::{DateTime, Utc};
use tracing::field::Empty;

use crate::domain::error::ArtifactError;
use crate::domain::manifest::INDEX;
use crate::domain::models::{ArtifactVersion, VersionNumber};
use crate::domain::origins::ContentOrigins;
use crate::domain::ports::VersionSaved;
use crate::domain::preview::api::{PreviewRendering, PreviewsApi};
use crate::domain::preview::models::{
    DuePreview, MAX_PREVIEW_BYTES, PreviewImage, PreviewSubject, RenderFailure, RenderOutcome,
    RenderRequest,
};
use crate::domain::preview::ports::{
    PreviewImages, PreviewRenderer, PreviewStore, PreviewSubjects,
};
use crate::domain::runtime_models::CredentialScope;
use crate::domain::runtime_ports::CredentialIssuer;
use crate::domain::token::{ContentTokens, Viewer};

/// How long after a save its render waits, so a burst of saves renders once,
/// at the version current then.
pub const SAVE_DEBOUNCE: Duration = Duration::from_secs(30);
/// How long a renderer holds a claimed render before another may take it.
pub const RENDER_LEASE: Duration = Duration::from_secs(120);
/// Renders tried before giving up until something asks again.
pub const MAX_ATTEMPTS: u8 = 3;
/// How old a preview gets before a reader's request renders it again: the
/// page's own database and shared reads change after a save.
pub const STALE_AFTER: Duration = Duration::from_secs(24 * 60 * 60);
/// How long the render's read credential lasts: the render takes seconds.
const CREDENTIAL_LIFETIME: Duration = Duration::from_secs(120);

/// The adapters previews run over.
pub struct PreviewPorts<Store, Images, Renderer, Subjects, Credentials> {
    /// Which artifacts have a preview and which wait for one.
    pub store: Store,
    /// The stored images.
    pub images: Images,
    /// The headless browser.
    pub renderer: Renderer,
    /// What a render pictures.
    pub subjects: Subjects,
    /// Signs the render's read credential.
    pub credentials: Credentials,
}

/// The preview service over its ports.
pub struct PreviewService<Store, Images, Renderer, Subjects, Credentials> {
    ports: PreviewPorts<Store, Images, Renderer, Subjects, Credentials>,
    tokens: ContentTokens,
    origins: ContentOrigins,
}

fn chrono_duration(duration: Duration) -> chrono::Duration {
    chrono::Duration::from_std(duration).unwrap_or(chrono::Duration::MAX)
}

/// Whether `bytes` is a WebP image no larger than a preview may be.
fn is_preview_image(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_PREVIEW_BYTES
        && bytes.get(0..4) == Some(b"RIFF".as_slice())
        && bytes.get(8..12) == Some(b"WEBP".as_slice())
}

impl<Store, Images, Renderer, Subjects, Credentials>
    PreviewService<Store, Images, Renderer, Subjects, Credentials>
where
    Store: PreviewStore,
    Images: PreviewImages,
    Renderer: PreviewRenderer,
    Subjects: PreviewSubjects,
    Credentials: CredentialIssuer,
{
    /// The service over its adapters, opening pages with content tokens
    /// signed by `tokens` on `origins`.
    pub fn new(
        ports: PreviewPorts<Store, Images, Renderer, Subjects, Credentials>,
        tokens: ContentTokens,
        origins: ContentOrigins,
    ) -> Self {
        Self {
            ports,
            tokens,
            origins,
        }
    }

    /// What the renderer opens for `subject`: its current page as its owner,
    /// with a read credential the render host holds to the page's own
    /// database and shared reads.
    async fn render_request(
        &self,
        due: &DuePreview,
        subject: &PreviewSubject,
        now: DateTime<Utc>,
    ) -> Result<RenderRequest, ArtifactError> {
        let document_id = &due.document_id;
        let viewer = subject
            .owner
            .clone()
            .map_or(Viewer::Visitor, Viewer::Person);
        let token = self
            .tokens
            .issue(document_id, subject.version, &viewer, now)?;
        let page_url = self.origins.page_url(document_id, &token.token, INDEX);
        let frame_url = self
            .origins
            .frame_url(document_id, subject.version, &page_url);
        let credential = match &subject.owner {
            Some(owner) => {
                let artifact_id =
                    uuid::Uuid::parse_str(document_id).map_err(|_| ArtifactError::NotFound)?;
                let issued = self
                    .ports
                    .credentials
                    .issue(
                        owner,
                        artifact_id,
                        CredentialScope::View,
                        CREDENTIAL_LIFETIME,
                    )
                    .await?;
                Some(issued.token)
            }
            None => None,
        };
        Ok(RenderRequest {
            document_id: document_id.clone(),
            version: subject.version,
            frame_url,
            credential,
            own_database_id: due.own_database_id,
        })
    }

    /// Render the current version of `due`'s artifact and store it.
    #[tracing::instrument(
        name = "artifact.preview.render",
        skip_all,
        fields(
            document_id = %due.document_id,
            attempt = due.attempts,
            version = Empty,
            outcome = Empty,
            failure = Empty,
            bytes = Empty,
        )
    )]
    async fn render_one(&self, due: &DuePreview) -> RenderOutcome {
        let span = tracing::Span::current();
        let outcome = match self.try_render(due).await {
            Ok(outcome) => outcome,
            Err(error) => {
                tracing::error!(error = %error, "could not render an artifact preview");
                self.retry_or_give_up(due).await;
                RenderOutcome::Failed
            }
        };
        span.record("outcome", outcome.as_str());
        outcome
    }

    async fn try_render(&self, due: &DuePreview) -> Result<RenderOutcome, ArtifactError> {
        let span = tracing::Span::current();
        // A render that died on its last attempt left its lease to lapse.
        if due.attempts > MAX_ATTEMPTS {
            self.ports.store.gave_up(due, Utc::now()).await?;
            return Ok(RenderOutcome::GaveUp);
        }
        let Some(subject) = self.ports.subjects.subject(&due.document_id).await? else {
            self.ports.store.gave_up(due, Utc::now()).await?;
            return Ok(RenderOutcome::Gone);
        };
        span.record("version", subject.version);
        let request = self.render_request(due, &subject, Utc::now()).await?;
        let bytes = match self.ports.renderer.render(&request).await {
            Ok(bytes) if is_preview_image(&bytes) => bytes,
            Ok(_) => return Ok(self.failed(due, RenderFailure::BadImage).await),
            Err(failure) => return Ok(self.failed(due, failure).await),
        };
        span.record("bytes", bytes.len());
        self.ports
            .images
            .put_preview(&due.document_id, subject.version, bytes)
            .await?;
        self.ports
            .store
            .rendered(due, subject.version, Utc::now())
            .await?;
        Ok(RenderOutcome::Rendered)
    }

    async fn failed(&self, due: &DuePreview, failure: RenderFailure) -> RenderOutcome {
        tracing::Span::current().record("failure", failure.as_str());
        tracing::warn!(
            failure = failure.as_str(),
            "an artifact preview did not render"
        );
        self.retry_or_give_up(due).await;
        RenderOutcome::Failed
    }

    /// Leave the lease to lapse, so another round tries again, unless this
    /// was the last attempt.
    async fn retry_or_give_up(&self, due: &DuePreview) {
        if due.attempts < MAX_ATTEMPTS {
            return;
        }
        if let Err(error) = self.ports.store.gave_up(due, Utc::now()).await {
            tracing::error!(error = %error, "could not stop asking for an artifact preview");
        }
    }
}

impl<Store, Images, Renderer, Subjects, Credentials> PreviewRendering
    for PreviewService<Store, Images, Renderer, Subjects, Credentials>
where
    Store: PreviewStore,
    Images: PreviewImages,
    Renderer: PreviewRenderer,
    Subjects: PreviewSubjects,
    Credentials: CredentialIssuer,
{
    #[tracing::instrument(name = "artifact.preview.render_due", skip_all, fields(claimed = Empty), err)]
    async fn render_due(&self, now: DateTime<Utc>, limit: i64) -> Result<usize, ArtifactError> {
        let due = self
            .ports
            .store
            .claim_due(now, now + chrono_duration(RENDER_LEASE), limit)
            .await?;
        tracing::Span::current().record("claimed", due.len());
        for preview in &due {
            self.render_one(preview).await;
        }
        Ok(due.len())
    }
}

impl<Store, Images, Renderer, Subjects, Credentials> PreviewsApi
    for PreviewService<Store, Images, Renderer, Subjects, Credentials>
where
    Store: PreviewStore,
    Images: PreviewImages,
    Renderer: PreviewRenderer,
    Subjects: PreviewSubjects,
    Credentials: CredentialIssuer,
{
    #[tracing::instrument(
        name = "artifact.preview.read",
        skip(self, now),
        fields(version = Empty, requested = Empty),
        err(level = tracing::Level::INFO)
    )]
    async fn preview(
        &self,
        document_id: &str,
        now: DateTime<Utc>,
    ) -> Result<PreviewImage, ArtifactError> {
        let span = tracing::Span::current();
        // A reader looking is what keeps a preview current: the page's data
        // changes without a save.
        match self
            .ports
            .store
            .request_if_stale(document_id, now, now - chrono_duration(STALE_AFTER))
            .await
        {
            Ok(requested) => {
                span.record("requested", requested);
            }
            Err(error) => tracing::error!(error = %error, "could not ask for an artifact preview"),
        }
        let version: VersionNumber = self
            .ports
            .store
            .preview_version(document_id)
            .await?
            .ok_or(ArtifactError::NotFound)?;
        span.record("version", version);
        let bytes = self.ports.images.get_preview(document_id, version).await?;
        Ok(PreviewImage { version, bytes })
    }
}

impl<Store, Images, Renderer, Subjects, Credentials> VersionSaved
    for PreviewService<Store, Images, Renderer, Subjects, Credentials>
where
    Store: PreviewStore,
    Images: PreviewImages,
    Renderer: PreviewRenderer,
    Subjects: PreviewSubjects,
    Credentials: CredentialIssuer,
{
    async fn saved(&self, _base: Option<&ArtifactVersion>, version: &ArtifactVersion) {
        let due_at = Utc::now() + chrono_duration(SAVE_DEBOUNCE);
        if let Err(error) = self.ports.store.request(&version.document_id, due_at).await {
            tracing::error!(error = %error, "could not ask for an artifact preview");
        }
    }
}

#[cfg(test)]
mod test;

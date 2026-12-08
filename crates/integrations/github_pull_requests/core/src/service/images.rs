//! Serving a pull request's attachment images to callers who can view one of its records.
//!
//! The record access check alone is not enough: the image is read with the caller's GitHub
//! repository access, and only from a body of this pull request that holds the attachment, so
//! a viewer of one pull request can never read another one's attachment through it.

use entity_access_core::models::{EntityAccessReceipt, ViewAccessLevel};

use super::changes::stored_pull_request_ref;
use crate::{
    models::{
        GithubAttachmentId, GithubPullRequestImage, GithubPullRequestImageError, PullRequestBody,
    },
    ports::{GithubPullRequestImageReader, GithubPullRequestImages, GithubPullRequestService},
};

#[cfg(test)]
mod test;

/// Serves attachment images of the pull requests behind records the caller can view.
pub struct GithubPullRequestImagesServiceImpl<PullRequests, Reader> {
    pull_requests: PullRequests,
    reader: Reader,
}

impl<PullRequests, Reader> GithubPullRequestImagesServiceImpl<PullRequests, Reader>
where
    PullRequests: GithubPullRequestService,
    Reader: GithubPullRequestImageReader,
{
    /// Resolve records through `pull_requests` and read images through `reader`.
    pub fn new(pull_requests: PullRequests, reader: Reader) -> Self {
        Self {
            pull_requests,
            reader,
        }
    }
}

impl<PullRequests, Reader> GithubPullRequestImages
    for GithubPullRequestImagesServiceImpl<PullRequests, Reader>
where
    PullRequests: GithubPullRequestService,
    Reader: GithubPullRequestImageReader,
{
    #[tracing::instrument(
        skip_all,
        fields(
            attachment_id = tracing::field::Empty,
            bodies = tracing::field::Empty,
            body = tracing::field::Empty,
            outcome = tracing::field::Empty
        )
    )]
    async fn image(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        url: &str,
    ) -> Result<GithubPullRequestImage, GithubPullRequestImageError> {
        // Expected misses are outcomes, not errors; the route logs Macro's own failures.
        self.read_image(receipt, url).await.inspect_err(|error| {
            tracing::Span::current().record("outcome", error.kind());
        })
    }
}

impl<PullRequests, Reader> GithubPullRequestImagesServiceImpl<PullRequests, Reader>
where
    PullRequests: GithubPullRequestService,
    Reader: GithubPullRequestImageReader,
{
    async fn read_image(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        url: &str,
    ) -> Result<GithubPullRequestImage, GithubPullRequestImageError> {
        let attachment =
            GithubAttachmentId::parse(url).ok_or(GithubPullRequestImageError::NotFound)?;
        let span = tracing::Span::current();
        span.record("attachment_id", tracing::field::display(attachment));

        let user = receipt
            .get_authenticated_user()
            .cloned()
            .map_err(|_| GithubPullRequestImageError::Unauthorized)?;
        let stored = self.pull_requests.get_pull_request_content(receipt).await?;
        let bodies = PullRequestBody::holding(&stored, attachment);
        span.record("bodies", bodies.len());
        let pull_request =
            stored_pull_request_ref(&stored).ok_or(GithubPullRequestImageError::NotFound)?;

        // A body that mentions the attachment without GitHub rendering it (inside code) shows no
        // image; the next body that holds it may.
        for body in bodies {
            match self
                .reader
                .read(&user, &pull_request, body, attachment)
                .await
            {
                Err(GithubPullRequestImageError::NotFound) => {}
                result => {
                    span.record("body", body.kind());
                    return result;
                }
            }
        }
        Err(GithubPullRequestImageError::NotFound)
    }
}

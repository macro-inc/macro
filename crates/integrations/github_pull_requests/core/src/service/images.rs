//! Serving a pull request's images to callers who can view one of its records.
//!
//! The record access check alone is not enough: the image is read with the caller's GitHub
//! repository access, and only when a body of this pull request shows it (an attachment it holds,
//! or a file of its repository it links to), so a viewer of one pull request can never read
//! another one's image, or any other file, through it.

use entity_access_core::models::{EntityAccessReceipt, ViewAccessLevel};
use macro_user_id::user_id::MacroUserIdStr;

use super::changes::stored_pull_request_ref;
use crate::{
    models::{
        GithubAttachmentId, GithubPullRequestImage, GithubPullRequestImageError,
        GithubRepositoryFile, PullRequestBody, StoredGithubPullRequest,
    },
    ports::{GithubPullRequestImageReader, GithubPullRequestImages, GithubPullRequestService},
};

#[cfg(test)]
mod test;

/// Serves the images of the pull requests behind records the caller can view.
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
            image = tracing::field::Empty,
            attachment_id = tracing::field::Empty,
            repository = tracing::field::Empty,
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
        let span = tracing::Span::current();
        let image = GithubAttachmentId::parse(url)
            .map(ImageLink::Attachment)
            .or_else(|| GithubRepositoryFile::parse(url).map(ImageLink::RepositoryFile))
            .ok_or(GithubPullRequestImageError::NotFound)?;

        let user = receipt
            .get_authenticated_user()
            .cloned()
            .map_err(|_| GithubPullRequestImageError::Unauthorized)?;
        let stored = self.pull_requests.get_pull_request_content(receipt).await?;

        match image {
            ImageLink::Attachment(attachment) => {
                span.record("image", "attachment");
                self.read_attachment(&user, &stored, attachment).await
            }
            ImageLink::RepositoryFile(file) => {
                span.record("image", "repository_file");
                self.read_repository_file(&user, &stored, &file).await
            }
        }
    }

    async fn read_attachment(
        &self,
        user: &MacroUserIdStr<'static>,
        stored: &StoredGithubPullRequest,
        attachment: GithubAttachmentId,
    ) -> Result<GithubPullRequestImage, GithubPullRequestImageError> {
        let span = tracing::Span::current();
        span.record("attachment_id", tracing::field::display(attachment));
        let bodies = PullRequestBody::holding(stored, attachment);
        span.record("bodies", bodies.len());
        let pull_request =
            stored_pull_request_ref(stored).ok_or(GithubPullRequestImageError::NotFound)?;

        // A body that mentions the attachment without GitHub rendering it (inside code) shows no
        // image; the next body that holds it may.
        for body in bodies {
            match self
                .reader
                .read(user, &pull_request, body, attachment)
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

    /// A file of the pull request's own repository that one of its bodies links to. A link to
    /// another repository is not read through the pull request.
    async fn read_repository_file(
        &self,
        user: &MacroUserIdStr<'static>,
        stored: &StoredGithubPullRequest,
        file: &GithubRepositoryFile,
    ) -> Result<GithubPullRequestImage, GithubPullRequestImageError> {
        tracing::Span::current().record("repository", tracing::field::display(&file.repository));
        let pull_request =
            stored_pull_request_ref(stored).ok_or(GithubPullRequestImageError::NotFound)?;
        if !file.is_in(&pull_request.repository) || !file.is_linked_from(stored) {
            return Err(GithubPullRequestImageError::NotFound);
        }

        let content_type = file
            .image_type()
            .ok_or(GithubPullRequestImageError::Unsupported)?;
        self.reader
            .read_repository_file(user, file, content_type)
            .await
    }
}

/// What an image URL in a pull request's Markdown names.
enum ImageLink {
    /// A file uploaded to a body.
    Attachment(GithubAttachmentId),
    /// A file committed to a repository.
    RepositoryFile(GithubRepositoryFile),
}

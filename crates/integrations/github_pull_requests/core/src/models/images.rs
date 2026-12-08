//! Images attached to a pull request's description, comments and reviews.
//!
//! GitHub serves an attachment of a private repository only to someone signed in with access to
//! it, so its Markdown URL cannot be fetched anonymously. The HTML GitHub renders for the same
//! body (`body_html`) names each attachment by a short-lived signed URL instead. These types find
//! which stored body holds an attachment and which signed URL in its HTML is that attachment.

use nom::{
    IResult, Parser,
    bytes::complete::{tag, take_till1, take_until},
    character::complete::{char, digit1},
    multi::many0,
    sequence::{preceded, terminated},
};
use upstream_error::UpstreamError;
use uuid::Uuid;

use super::{GithubPullRequestError, StoredGithubPullRequest};

#[cfg(test)]
mod test;

/// The host GitHub serves signed attachment URLs from.
pub const GITHUB_SIGNED_ATTACHMENT_HOST: &str = "private-user-images.githubusercontent.com";

const GITHUB_HOST: &str = "github.com";

/// The id GitHub gives an uploaded attachment. Every URL GitHub writes for the attachment carries
/// it: `github.com/user-attachments/assets/{id}`, the older
/// `github.com/{owner}/{repo}/assets/{user}/{id}`, and the signed
/// `private-user-images.githubusercontent.com/{user}/{n}-{id}.{ext}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GithubAttachmentId(Uuid);

impl GithubAttachmentId {
    /// The attachment `url` names; `None` for any other URL.
    #[must_use]
    pub fn parse(url: &str) -> Option<Self> {
        let url = url::Url::parse(url).ok()?;
        if url.scheme() != "https" || url.port().is_some() || !url.username().is_empty() {
            return None;
        }
        let segments: Vec<&str> = url.path_segments()?.collect();
        let id = match (url.host_str()?, segments.as_slice()) {
            (GITHUB_HOST, ["user-attachments", "assets", id]) => *id,
            (GITHUB_HOST, [_owner, _repo, "assets", user, id]) if is_number(user) => *id,
            (GITHUB_SIGNED_ATTACHMENT_HOST, [user, file]) if is_number(user) => {
                signed_file_attachment(file)?
            }
            _ => return None,
        };
        Uuid::try_parse(id).ok().map(Self)
    }

    /// The hyphenated, lowercase spelling GitHub writes.
    #[must_use]
    pub fn as_str(&self) -> String {
        self.0.hyphenated().to_string()
    }
}

impl std::fmt::Display for GithubAttachmentId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0.hyphenated())
    }
}

fn is_number(segment: &str) -> bool {
    !segment.is_empty() && segment.bytes().all(|byte| byte.is_ascii_digit())
}

/// The attachment id in a signed file name, `{n}-{id}.{ext}`.
fn signed_file_attachment(file: &str) -> Option<&str> {
    let parsed: IResult<&str, &str> =
        preceded((digit1, char('-')), take_till1(|c| c == '.')).parse(file);
    parsed.ok().map(|(_extension, id)| id)
}

/// Every double-quoted `src` attribute value in `html`, in order.
fn source_attributes(html: &str) -> Vec<&str> {
    const SOURCE: &str = "src=\"";
    let parsed: IResult<&str, Vec<&str>> = many0(preceded(
        (take_until(SOURCE), tag(SOURCE)),
        terminated(take_until("\""), char('"')),
    ))
    .parse(html);
    parsed.map(|(_rest, sources)| sources).unwrap_or_default()
}

/// The body of a pull request that GitHub renders on its own, and so the one GitHub call that
/// returns its HTML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullRequestBody {
    /// The pull request's description.
    Description,
    /// A comment on the pull request's conversation, by its GitHub id.
    IssueComment(u64),
    /// A comment on the pull request's diff, by its GitHub id.
    ReviewComment(u64),
    /// A submitted review's summary, by its GitHub id.
    Review(u64),
}

impl PullRequestBody {
    /// The span label for this kind of body.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Description => "description",
            Self::IssueComment(_) => "issue_comment",
            Self::ReviewComment(_) => "review_comment",
            Self::Review(_) => "review",
        }
    }

    /// The bodies of `pull_request` that hold `attachment`, as stored when the pull request was
    /// last synced: the description first, then comments in order, at most
    /// [`MAX_BODIES_HOLDING_ATTACHMENT`]. Empty when none does, so an attachment of another pull
    /// request is never read through this one. A body can mention an attachment without GitHub
    /// rendering it (inside code), so callers try the next one when a body shows no image.
    #[must_use]
    pub fn holding(
        pull_request: &StoredGithubPullRequest,
        attachment: GithubAttachmentId,
    ) -> Vec<Self> {
        let id = attachment.as_str();
        let holds = |body: &str| body.to_ascii_lowercase().contains(&id);
        let description = pull_request
            .description
            .as_deref()
            .is_some_and(holds)
            .then_some(Self::Description);
        let comments = pull_request
            .comments
            .iter()
            .filter(|comment| holds(&comment.body))
            .filter_map(|comment| match comment.source.as_str() {
                "issue_comment" => Some(Self::IssueComment(comment.id)),
                "review_comment" => Some(Self::ReviewComment(comment.id)),
                "review" => Some(Self::Review(comment.id)),
                _ => None,
            });
        description
            .into_iter()
            .chain(comments)
            .take(MAX_BODIES_HOLDING_ATTACHMENT)
            .collect()
    }
}

/// The most bodies one image request reads from GitHub. A body quoting an attachment in code
/// shows no image; a few tries find the one that renders it, without letting a pull request
/// that repeats an attachment in every comment cost one GitHub call per comment.
pub const MAX_BODIES_HOLDING_ATTACHMENT: usize = 3;

/// The signed URL GitHub rendered for `attachment` in `body_html`, an `<img src>` on
/// [`GITHUB_SIGNED_ATTACHMENT_HOST`]. `None` when the HTML has none.
#[must_use]
pub fn signed_attachment_url(body_html: &str, attachment: GithubAttachmentId) -> Option<String> {
    let signed_origin = format!("https://{GITHUB_SIGNED_ATTACHMENT_HOST}/");
    source_attributes(body_html)
        .into_iter()
        .map(|value| value.replace("&amp;", "&"))
        .find(|url| {
            url.starts_with(&signed_origin) && GithubAttachmentId::parse(url) == Some(attachment)
        })
}

/// The image types an attachment is served as. Each renders as an image and never as a document,
/// whatever origin serves it.
pub const GITHUB_ATTACHMENT_IMAGE_TYPES: &[&str] =
    &["image/png", "image/jpeg", "image/gif", "image/webp"];

/// An attachment's image, read from GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubPullRequestImage {
    /// One of [`GITHUB_ATTACHMENT_IMAGE_TYPES`].
    pub content_type: &'static str,
    /// The image file.
    pub bytes: Vec<u8>,
}

/// Why an attachment's image could not be served.
#[derive(Debug, thiserror::Error)]
pub enum GithubPullRequestImageError {
    /// The URL is not an attachment of the pull request the caller can see, or GitHub no longer
    /// has it.
    #[error("pull request image not found")]
    NotFound,
    /// Reading an image needs an authenticated user, whose GitHub access it is read with.
    #[error("reading a pull request image needs an authenticated user")]
    Unauthorized,
    /// The caller may not reach the repository through the GitHub App.
    #[error("the repository is not reachable through the configured GitHub App")]
    Unavailable,
    /// The attachment is not an image Macro serves, or is too large.
    #[error("the attachment is not a supported image")]
    Unsupported,
    /// GitHub failed or throttled.
    #[error(transparent)]
    Upstream(UpstreamError),
    /// Reading the pull request failed.
    #[error(transparent)]
    PullRequest(#[from] GithubPullRequestError),
    /// Anything else.
    #[error(transparent)]
    Other(anyhow::Error),
}

impl GithubPullRequestImageError {
    /// A fixed name for the error, for span fields. Expected outcomes (a missing attachment, no
    /// repository access, an unsupported type) are not failures of Macro's.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Unauthorized => "unauthorized",
            Self::Unavailable => "unavailable",
            Self::Unsupported => "unsupported",
            Self::Upstream(_) => "upstream",
            Self::PullRequest(_) => "pull_request",
            Self::Other(_) => "other",
        }
    }
}

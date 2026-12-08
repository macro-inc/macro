use std::sync::{Arc, Mutex};

use entity_access_core::models::EntityType;
use foreign_entity_core::models::ForeignEntity;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::*;
use crate::models::{
    EnrichedGithubPullRequest, GithubPullRequestComment, GithubPullRequestError,
    MAX_BODIES_HOLDING_ATTACHMENT, PullRequestRef, StoredGithubPullRequest,
    UpsertGithubPullRequest, UpsertedGithubPullRequest,
};

const USER: &str = "macro|user@example.com";
const ATTACHMENT: &str = "e219d3e6-d2cd-4222-8f04-9838f84db1a3";
const PNG: &[u8] = b"\x89PNG";

type Read = (String, u64, PullRequestBody, String);

/// Records what it was asked to read and answers with an image, except for the bodies in
/// `unrendered`, where GitHub shows none.
#[derive(Default)]
struct StubReader {
    reads: Mutex<Vec<Read>>,
    unrendered: Vec<PullRequestBody>,
}

impl StubReader {
    fn reads(&self) -> Vec<Read> {
        self.reads.lock().unwrap().clone()
    }
}

impl GithubPullRequestImageReader for Arc<StubReader> {
    async fn read(
        &self,
        _user: &MacroUserIdStr<'static>,
        pull_request: &PullRequestRef,
        body: PullRequestBody,
        attachment: GithubAttachmentId,
    ) -> Result<GithubPullRequestImage, GithubPullRequestImageError> {
        self.reads.lock().unwrap().push((
            pull_request.repository.to_string(),
            pull_request.number.get(),
            body,
            attachment.to_string(),
        ));
        if self.unrendered.contains(&body) {
            return Err(GithubPullRequestImageError::NotFound);
        }
        Ok(GithubPullRequestImage {
            content_type: "image/png",
            bytes: PNG.to_vec(),
        })
    }
}

struct StubPullRequests {
    stored: StoredGithubPullRequest,
}

impl GithubPullRequestService for StubPullRequests {
    async fn upsert_pull_request(
        &self,
        _upsert: UpsertGithubPullRequest,
    ) -> Result<UpsertedGithubPullRequest, GithubPullRequestError> {
        unreachable!("images never write pull requests")
    }

    async fn refresh_pull_request(
        &self,
        _pull_request: &EnrichedGithubPullRequest,
    ) -> Result<Vec<ForeignEntity>, GithubPullRequestError> {
        unreachable!("images never write pull requests")
    }

    async fn lock_stack_sync(
        &self,
        _repository: &str,
    ) -> Result<Box<dyn Send>, GithubPullRequestError> {
        unreachable!("images never sync stacks")
    }

    async fn stored_stack(
        &self,
        _github_key: &str,
    ) -> Result<Option<crate::models::CodeReviewStack>, GithubPullRequestError> {
        unreachable!("images never read stacks")
    }

    async fn stored_stacks(
        &self,
        _repository_id: i64,
        _keys: &[String],
    ) -> Result<
        std::collections::BTreeMap<String, Option<crate::models::CodeReviewStack>>,
        GithubPullRequestError,
    > {
        unreachable!("images never read stack snapshots")
    }

    async fn update_stacks(
        &self,
        _repository_id: i64,
        _updates: &[crate::models::GithubPullRequestStackUpdate],
    ) -> Result<(), GithubPullRequestError> {
        unreachable!("images never sync stacks")
    }

    async fn stored_sources(
        &self,
        _github_key: &str,
    ) -> Result<Vec<foreign_entity_core::models::SourceId>, GithubPullRequestError> {
        unreachable!("images never look for stored records")
    }

    async fn get_pull_request(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<StoredGithubPullRequest, GithubPullRequestError> {
        Ok(self.stored.clone())
    }

    async fn get_pull_request_content(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<StoredGithubPullRequest, GithubPullRequestError> {
        Ok(self.stored.clone())
    }
}

fn stored_pull_request(
    description: Option<&str>,
    comments: Vec<GithubPullRequestComment>,
) -> StoredGithubPullRequest {
    StoredGithubPullRequest {
        stack: None,
        id: Uuid::new_v4(),
        github_key: "macro/app/pull/7".to_string(),
        owner: "macro".to_string(),
        repo: "app".to_string(),
        number: 7,
        url: "https://github.com/macro/app/pull/7".to_string(),
        title: None,
        status: None,
        draft: false,
        author_login: None,
        author_github_user_id: None,
        description: description.map(str::to_string),
        additions: None,
        deletions: None,
        assignees: Vec::new(),
        labels: Vec::new(),
        requested_reviewer_github_user_ids: Vec::new(),
        reviews: Vec::new(),
        review_decision: None,
        comments,
        checks: Vec::new(),
        github_updated_at: None,
        github_created_at: None,
        requested_reviewers: Vec::new(),
        default_branch: None,
        linked_macro_users: std::collections::BTreeMap::new(),
        base: None,
        head: None,
        merged_by: None,
        closed_by: None,
        closed_at: None,
        merged_at: None,
    }
}

fn comment(id: u64, source: &str, body: &str) -> GithubPullRequestComment {
    GithubPullRequestComment {
        id,
        body: body.to_string(),
        author_login: None,
        author_id: None,
        author_association: None,
        url: None,
        created_at: None,
        updated_at: None,
        source: source.to_string(),
        review_state: None,
        in_reply_to_id: None,
        pull_request_review_id: None,
        path: None,
        line: None,
        original_line: None,
    }
}

fn receipt() -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_authenticated_user(
        MacroUserIdStr::parse_from_str(USER).unwrap(),
        &Uuid::new_v4().to_string(),
        EntityType::ForeignEntity,
    )
}

fn attachment_markdown() -> String {
    format!("<img width=\"600\" src=\"https://github.com/user-attachments/assets/{ATTACHMENT}\" />")
}

fn attachment_url() -> String {
    format!("https://github.com/user-attachments/assets/{ATTACHMENT}")
}

fn service(
    stored: StoredGithubPullRequest,
    reader: &Arc<StubReader>,
) -> GithubPullRequestImagesServiceImpl<StubPullRequests, Arc<StubReader>> {
    GithubPullRequestImagesServiceImpl::new(StubPullRequests { stored }, reader.clone())
}

#[tokio::test]
async fn an_attachment_in_the_description_is_read_from_the_description() {
    let reader = Arc::new(StubReader::default());
    let service = service(
        stored_pull_request(Some(&attachment_markdown()), Vec::new()),
        &reader,
    );

    let image = service.image(receipt(), &attachment_url()).await.unwrap();

    assert_eq!(image.bytes, PNG);
    assert_eq!(
        reader.reads(),
        vec![(
            "macro/app".to_string(),
            7,
            PullRequestBody::Description,
            ATTACHMENT.to_string()
        )]
    );
}

#[tokio::test]
async fn an_attachment_in_a_comment_is_read_from_the_first_comment_holding_it() {
    let reader = Arc::new(StubReader::default());
    let service = service(
        stored_pull_request(
            Some("No pictures here"),
            vec![
                comment(1, "issue_comment", "Looks good"),
                comment(2, "review_comment", &attachment_markdown()),
                comment(3, "review", &attachment_markdown()),
            ],
        ),
        &reader,
    );

    service.image(receipt(), &attachment_url()).await.unwrap();

    assert_eq!(reader.reads()[0].2, PullRequestBody::ReviewComment(2));
}

#[tokio::test]
async fn a_body_that_shows_no_image_moves_on_to_the_next_body_holding_it() {
    let reader = Arc::new(StubReader {
        unrendered: vec![PullRequestBody::Description],
        ..StubReader::default()
    });
    let service = service(
        stored_pull_request(
            Some(&format!("```\n{}\n```", attachment_url())),
            vec![comment(3, "review", &attachment_markdown())],
        ),
        &reader,
    );

    let image = service.image(receipt(), &attachment_url()).await.unwrap();

    assert_eq!(image.bytes, PNG);
    let bodies: Vec<_> = reader.reads().into_iter().map(|read| read.2).collect();
    assert_eq!(
        bodies,
        vec![PullRequestBody::Description, PullRequestBody::Review(3)]
    );
}

#[tokio::test]
async fn an_attachment_no_body_shows_is_not_found_after_a_few_bodies() {
    let comments: Vec<_> = (1..=5)
        .map(|id| comment(id, "issue_comment", &attachment_markdown()))
        .collect();
    let reader = Arc::new(StubReader {
        unrendered: (1..=5).map(PullRequestBody::IssueComment).collect(),
        ..StubReader::default()
    });
    let service = service(stored_pull_request(None, comments), &reader);

    let result = service.image(receipt(), &attachment_url()).await;

    assert!(matches!(result, Err(GithubPullRequestImageError::NotFound)));
    assert_eq!(reader.reads().len(), MAX_BODIES_HOLDING_ATTACHMENT);
}

#[tokio::test]
async fn an_attachment_the_pull_request_does_not_hold_is_never_read() {
    let reader = Arc::new(StubReader::default());
    let service = service(
        stored_pull_request(
            Some(
                "![](https://github.com/user-attachments/assets/00000000-0000-4000-8000-000000000000)",
            ),
            vec![comment(1, "issue_comment", "Looks good")],
        ),
        &reader,
    );

    let result = service.image(receipt(), &attachment_url()).await;

    assert!(matches!(result, Err(GithubPullRequestImageError::NotFound)));
    assert!(reader.reads().is_empty());
}

#[tokio::test]
async fn a_url_that_is_not_a_github_attachment_is_never_read() {
    let reader = Arc::new(StubReader::default());
    let service = service(
        stored_pull_request(Some("![](https://example.com/a.png)"), Vec::new()),
        &reader,
    );

    let result = service.image(receipt(), "https://example.com/a.png").await;

    assert!(matches!(result, Err(GithubPullRequestImageError::NotFound)));
    assert!(reader.reads().is_empty());
}

#[tokio::test]
async fn a_caller_without_a_user_is_refused_before_anything_is_read() {
    let reader = Arc::new(StubReader::default());
    let service = service(
        stored_pull_request(Some(&attachment_markdown()), Vec::new()),
        &reader,
    );
    let receipt = EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_internal_user(
        &Uuid::new_v4().to_string(),
        EntityType::ForeignEntity,
    );

    let result = service.image(receipt, &attachment_url()).await;

    assert!(matches!(
        result,
        Err(GithubPullRequestImageError::Unauthorized)
    ));
    assert!(reader.reads().is_empty());
}

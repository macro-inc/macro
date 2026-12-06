use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use bot_id::{BotId, NonSystemBotId};
use macro_user_id::user_id::MacroUserIdStr;
use model::document::FileType;
use model_owner::CreationPrincipal;

use super::{
    DocumentCreator, MarkdownSubtype, NewDocumentMetadata, NewMarkdownTextDocument,
    NewNotionDocument, NewPlainTextDocument, RepoDocumentKind, RepoDocumentSubtype, file_shas,
};
use crate::domain::content::{DocumentContent, DocumentContentLocation, DocumentContentState};
use crate::domain::models::{CreateTaskRequest, DocumentError, InitialLinkShare, NewDocument};
use crate::domain::notion_markdown::NotionMarkdown;
use crate::domain::ports::create::{
    DocumentBytesUpload, DocumentBytesUploadPort, DocumentCreationService,
};
use crate::domain::ports::markdown::{
    MarkdownInitializationOptions, MarkdownInitializationPort, MarkdownSnapshot,
};
use crate::domain::ports::mentions::DocumentMentionTrackingPort;
use crate::domain::response::{
    CreateDocumentResponseData, DocumentResponse, DocumentResponseMetadataWithContent,
};
use model::document::response::DocumentResponseMetadata;

const DOCUMENT_ID: &str = "created-task";
const EMAIL_SEED: &str = r#"<m-document-mention>{"documentId":"thread-7","blockName":"email","documentName":"Re: invoice"}</m-document-mention>"#;

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|owner@example.com".to_string()).unwrap()
}

fn team_bot() -> CreationPrincipal {
    CreationPrincipal::TeamBot {
        bot: NonSystemBotId::new(BotId::TEST_A).unwrap(),
        team: uuid::Uuid::from_u128(7),
    }
}

#[derive(Default)]
struct FakeCreationService {
    calls: Mutex<Vec<(CreationPrincipal, NewDocument)>>,
    task_principals: Mutex<Vec<CreationPrincipal>>,
    lifecycle: Arc<Mutex<Vec<&'static str>>>,
    fail_content_update: Arc<AtomicBool>,
    fail_task_properties: Arc<AtomicBool>,
    content_ready: Mutex<bool>,
    snapshot_exists: Mutex<bool>,
}

fn fake_response(
    principal: &CreationPrincipal,
    id: &str,
    file_type: Option<String>,
    ready: bool,
) -> CreateDocumentResponseData {
    CreateDocumentResponseData {
        document_response: DocumentResponse {
            document_metadata: DocumentResponseMetadataWithContent::new(
                DocumentResponseMetadata {
                    appearance: None,
                    document_id: id.to_string(),
                    document_version_id: 1,
                    owner: principal.owner(),
                    document_name: "task".to_string(),
                    file_type: file_type.clone(),
                    sha: None,
                    branched_from_id: None,
                    branched_from_version_id: None,
                    document_family_id: None,
                    document_bom: None,
                    modification_data: None,
                    created_at: None,
                    updated_at: None,
                    sub_type: Some(document_sub_type::DocumentSubType::Task),
                },
                if ready {
                    DocumentContent::ready(DocumentContentLocation::SyncService)
                } else {
                    DocumentContent::pending()
                },
            ),
            presigned_url: None,
        },
        content_type: "text/markdown".to_string(),
        file_type,
    }
}

impl DocumentCreationService for FakeCreationService {
    async fn create_document(
        &self,
        principal: &CreationPrincipal,
        document: NewDocument,
        _job_id: Option<String>,
    ) -> Result<CreateDocumentResponseData, DocumentError> {
        let file_type = document.file_type.map(|kind| kind.to_string());
        let id = document
            .id
            .map(|id| id.to_string())
            .unwrap_or_else(|| DOCUMENT_ID.to_string());
        self.lifecycle.lock().unwrap().push("create");
        self.calls
            .lock()
            .unwrap()
            .push((principal.clone(), document));
        Ok(fake_response(principal, &id, file_type, false))
    }

    async fn existing_task(
        &self,
        principal: &CreationPrincipal,
        document_id: &str,
    ) -> Result<Option<CreateDocumentResponseData>, DocumentError> {
        let calls = self.calls.lock().unwrap();
        let Some((original_principal, original)) = calls.first() else {
            return Ok(None);
        };
        if original.id.map(|id| id.to_string()).as_deref() != Some(document_id) {
            return Ok(None);
        }
        if original_principal.owner() != principal.owner()
            || original.sub_type != Some(document_sub_type::DocumentSubType::Task)
        {
            return Err(DocumentError::Conflict(
                "task ownership or subtype mismatch".to_string(),
            ));
        }
        Ok(Some(fake_response(
            original_principal,
            document_id,
            original.file_type.map(|type_| type_.to_string()),
            *self.content_ready.lock().unwrap(),
        )))
    }

    async fn task_content_exists(&self, _: &str) -> Result<bool, DocumentError> {
        Ok(*self.snapshot_exists.lock().unwrap())
    }

    async fn apply_task_properties_strict(
        &self,
        principal: &CreationPrincipal,
        _: &str,
        _: &CreateTaskRequest,
    ) -> Result<(), DocumentError> {
        self.lifecycle.lock().unwrap().push("strict_properties");
        self.task_principals.lock().unwrap().push(principal.clone());
        if self.fail_task_properties.load(Ordering::SeqCst) {
            return Err(DocumentError::Internal(anyhow::anyhow!(
                "property write failed"
            )));
        }
        Ok(())
    }

    async fn initialize_canvas(&self, _document_id: &str) -> Result<(), DocumentError> {
        self.lifecycle.lock().unwrap().push("canvas_ready");
        if self.fail_content_update.load(Ordering::SeqCst) {
            return Err(DocumentError::Internal(anyhow::anyhow!(
                "Canvas initialization failed"
            )));
        }
        Ok(())
    }

    async fn handle_task_properties(
        &self,
        principal: &CreationPrincipal,
        _document_id: &str,
        _request: &CreateTaskRequest,
    ) -> Result<(), DocumentError> {
        self.task_principals.lock().unwrap().push(principal.clone());
        self.lifecycle.lock().unwrap().push("properties");
        if self.fail_task_properties.load(Ordering::SeqCst) {
            return Err(DocumentError::BadRequest(
                "You can't use that agent".to_string(),
            ));
        }
        Ok(())
    }

    async fn mark_document_uploaded(&self, _document_id: &str) -> Result<(), DocumentError> {
        panic!("unexpected mark_document_uploaded call")
    }

    async fn ready_imported_document(
        &self,
        document_id: &str,
        _edited_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), DocumentError> {
        self.set_document_content(
            document_id,
            DocumentContent::ready(crate::domain::content::DocumentContentLocation::SyncService),
        )
        .await
    }

    async fn set_document_content(
        &self,
        _document_id: &str,
        content: DocumentContent,
    ) -> Result<(), DocumentError> {
        self.lifecycle.lock().unwrap().push("content_ready");
        if self.fail_content_update.load(Ordering::SeqCst) {
            return Err(DocumentError::Internal(anyhow::anyhow!(
                "content update failed"
            )));
        }
        *self.content_ready.lock().unwrap() = content.state == DocumentContentState::Ready;
        Ok(())
    }

    async fn cleanup_created_document(&self, _document_id: &str) {
        self.lifecycle.lock().unwrap().push("cleanup");
    }
}

struct FakeMarkdownInitializer;

impl MarkdownInitializationPort for FakeMarkdownInitializer {
    async fn initialize_existing_markdown(
        &self,
        _document_id: &str,
        _markdown: &str,
        _options: MarkdownInitializationOptions,
    ) -> Result<Vec<u8>, DocumentError> {
        Ok(vec![1, 2, 3])
    }

    async fn initialize_existing_notion(
        &self,
        _document_id: &str,
        notion: &NotionMarkdown,
    ) -> Result<MarkdownSnapshot, DocumentError> {
        Ok(MarkdownSnapshot {
            snapshot: vec![4, 5, 6],
            markdown: format!("converted: {}", notion.markdown),
        })
    }
}

struct RecordingMarkdownInitializer {
    lifecycle: Arc<Mutex<Vec<&'static str>>>,
    received_pins: Arc<Mutex<Vec<Option<Vec<String>>>>>,
    fail: bool,
}

impl MarkdownInitializationPort for RecordingMarkdownInitializer {
    async fn initialize_existing_markdown(
        &self,
        _document_id: &str,
        _markdown: &str,
        options: MarkdownInitializationOptions,
    ) -> Result<Vec<u8>, DocumentError> {
        self.lifecycle.lock().unwrap().push("initialize");
        self.received_pins
            .lock()
            .unwrap()
            .push(options.initial_pins);
        if self.fail {
            return Err(DocumentError::Internal(anyhow::anyhow!(
                "initialization failed"
            )));
        }
        Ok(vec![1, 2, 3])
    }

    async fn initialize_existing_notion(
        &self,
        _document_id: &str,
        _notion: &NotionMarkdown,
    ) -> Result<MarkdownSnapshot, DocumentError> {
        panic!("unexpected initialize_existing_notion call")
    }
}

struct FakeBytesUploader;

impl DocumentBytesUploadPort for FakeBytesUploader {
    async fn upload_document_bytes(
        &self,
        _upload: DocumentBytesUpload,
    ) -> Result<(), DocumentError> {
        panic!("unexpected upload_document_bytes call")
    }
}

#[derive(Default)]
struct RecordingMentionTracker {
    calls: Mutex<Vec<(String, Option<String>, String)>>,
    fail: bool,
}

impl RecordingMentionTracker {
    fn failing() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            fail: true,
        }
    }

    fn calls(&self) -> Vec<(String, Option<String>, String)> {
        self.calls.lock().unwrap().clone()
    }
}

impl DocumentMentionTrackingPort for &RecordingMentionTracker {
    async fn track_document_mentions(
        &self,
        document_id: &str,
        user_id: Option<&MacroUserIdStr<'static>>,
        markdown: &str,
    ) -> anyhow::Result<()> {
        self.calls.lock().unwrap().push((
            document_id.to_string(),
            user_id.map(|user| user.as_ref().to_string()),
            markdown.to_string(),
        ));
        if self.fail {
            anyhow::bail!("lexical service unavailable");
        }
        Ok(())
    }
}

fn task_document(markdown: &str) -> NewMarkdownTextDocument {
    NewMarkdownTextDocument {
        metadata: NewDocumentMetadata::new("task"),
        markdown: markdown.to_string(),
        subtype: MarkdownSubtype::Task {
            property_values: None,
            pinned_property_definition_ids: None,
            share_with_team: false,
            team_id: None,
        },
    }
}

#[tokio::test]
async fn task_assignments_are_applied_only_after_content_is_readable() {
    let lifecycle = Arc::new(Mutex::new(Vec::new()));
    let tracker = RecordingMentionTracker::default();
    let creator = DocumentCreator::new(
        FakeCreationService {
            lifecycle: lifecycle.clone(),
            ..Default::default()
        },
        RecordingMarkdownInitializer {
            lifecycle: lifecycle.clone(),
            received_pins: Arc::new(Mutex::new(Vec::new())),
            fail: false,
        },
        FakeBytesUploader,
        &tracker,
    );

    creator
        .create_markdown_text(
            &CreationPrincipal::User(owner()),
            task_document("Do the assigned work"),
        )
        .await
        .unwrap();

    assert_eq!(
        *lifecycle.lock().unwrap(),
        ["create", "initialize", "content_ready", "properties"]
    );
}

#[tokio::test]
async fn task_creation_forwards_empty_field_pins_to_the_first_snapshot() {
    let lifecycle = Arc::new(Mutex::new(Vec::new()));
    let received_pins = Arc::new(Mutex::new(Vec::new()));
    let tracker = RecordingMentionTracker::default();
    let creator = DocumentCreator::new(
        FakeCreationService {
            lifecycle: lifecycle.clone(),
            ..Default::default()
        },
        RecordingMarkdownInitializer {
            lifecycle,
            received_pins: received_pins.clone(),
            fail: false,
        },
        FakeBytesUploader,
        &tracker,
    );
    let mut task = task_document("");
    if let MarkdownSubtype::Task {
        pinned_property_definition_ids,
        ..
    } = &mut task.subtype
    {
        *pinned_property_definition_ids = Some(vec!["empty-field".to_owned()]);
    }
    creator
        .create_markdown_text(&CreationPrincipal::User(owner()), task)
        .await
        .unwrap();
    assert_eq!(
        *received_pins.lock().unwrap(),
        [Some(vec!["empty-field".to_owned()])]
    );
}

#[tokio::test]
async fn failed_task_content_never_applies_assignments() {
    for fail_initialization in [true, false] {
        let lifecycle = Arc::new(Mutex::new(Vec::new()));
        let tracker = RecordingMentionTracker::default();
        let creator = DocumentCreator::new(
            FakeCreationService {
                lifecycle: lifecycle.clone(),
                fail_content_update: Arc::new(AtomicBool::new(!fail_initialization)),
                ..Default::default()
            },
            RecordingMarkdownInitializer {
                lifecycle: lifecycle.clone(),
                received_pins: Arc::new(Mutex::new(Vec::new())),
                fail: fail_initialization,
            },
            FakeBytesUploader,
            &tracker,
        );

        assert!(
            creator
                .create_markdown_text(
                    &CreationPrincipal::User(owner()),
                    task_document("Do the assigned work")
                )
                .await
                .is_err()
        );

        let lifecycle = lifecycle.lock().unwrap();
        assert!(!lifecycle.contains(&"properties"));
        assert_eq!(lifecycle.last(), Some(&"cleanup"));
        assert!(tracker.calls().is_empty());
    }
}

fn creator(
    tracker: &RecordingMentionTracker,
) -> DocumentCreator<
    FakeCreationService,
    FakeMarkdownInitializer,
    FakeBytesUploader,
    &RecordingMentionTracker,
> {
    DocumentCreator::new(
        FakeCreationService::default(),
        FakeMarkdownInitializer,
        FakeBytesUploader,
        tracker,
    )
}

fn repo_kind() -> RepoDocumentKind {
    RepoDocumentKind {
        file_type: Some(FileType::Md),
        sha: "sha".to_string(),
        subtype: RepoDocumentSubtype::Regular,
        team_id: None,
        share_with_team: false,
    }
}

#[tokio::test]
async fn markdown_creation_tracks_the_seeded_mentions_once() {
    let tracker = RecordingMentionTracker::default();

    creator(&tracker)
        .create_markdown_text(&CreationPrincipal::User(owner()), task_document(EMAIL_SEED))
        .await
        .expect("creation should succeed");

    assert_eq!(
        tracker.calls(),
        vec![(
            DOCUMENT_ID.to_string(),
            Some("macro|owner@example.com".to_string()),
            EMAIL_SEED.to_string(),
        )]
    );
}

#[tokio::test]
async fn notion_creation_tracks_the_mentions_of_the_converted_markdown() {
    let tracker = RecordingMentionTracker::default();

    let created = creator(&tracker)
        .create_notion_markdown(
            &CreationPrincipal::User(owner()),
            NewNotionDocument {
                metadata: NewDocumentMetadata::new("Roadmap"),
                notion: NotionMarkdown {
                    markdown: "<mention-page url=\"https://www.notion.so/p\">Plan</mention-page>"
                        .to_string(),
                    ..NotionMarkdown::default()
                },
                subtype: MarkdownSubtype::Note,
            },
        )
        .await
        .expect("creation should succeed");

    assert_eq!(created.initial_snapshot(), Some([4, 5, 6].as_slice()));
    assert_eq!(
        tracker.calls(),
        vec![(
            DOCUMENT_ID.to_string(),
            Some("macro|owner@example.com".to_string()),
            "converted: <mention-page url=\"https://www.notion.so/p\">Plan</mention-page>"
                .to_string(),
        )]
    );
}

#[tokio::test]
async fn mention_tracking_failure_does_not_fail_creation() {
    let tracker = RecordingMentionTracker::failing();

    let created = creator(&tracker)
        .create_markdown_text(&CreationPrincipal::User(owner()), task_document(EMAIL_SEED))
        .await
        .expect("creation should survive a mention tracking failure");

    assert_eq!(created.initial_snapshot(), Some([1, 2, 3].as_slice()));
    assert_eq!(tracker.calls().len(), 1);
}

#[tokio::test]
async fn a_task_is_created_and_propertied_as_one_principal() {
    let bot_for_user = CreationPrincipal::BotForUser {
        bot: bot_id::MACRO_AI_BOT_ID,
        user: owner(),
    };
    for principal in [CreationPrincipal::User(owner()), bot_for_user, team_bot()] {
        let tracker = RecordingMentionTracker::default();
        let creator = creator(&tracker);

        creator
            .create_markdown_text(&principal, task_document(EMAIL_SEED))
            .await
            .expect("creation should succeed");

        let calls = creator.document_service.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, principal);
        assert_eq!(
            *creator.document_service.task_principals.lock().unwrap(),
            vec![principal.clone()]
        );
    }
}

#[tokio::test]
async fn mentions_are_tracked_with_an_optional_acting_user() {
    let bot_for_user = CreationPrincipal::BotForUser {
        bot: bot_id::MACRO_AI_BOT_ID,
        user: owner(),
    };
    for (principal, expected_user) in [
        (bot_for_user, Some("macro|owner@example.com")),
        (team_bot(), None),
    ] {
        let tracker = RecordingMentionTracker::default();

        creator(&tracker)
            .create_markdown_text(&principal, task_document(EMAIL_SEED))
            .await
            .expect("creation should succeed");

        let tracked_users: Vec<Option<String>> = tracker
            .calls()
            .into_iter()
            .map(|(_, user, _)| user)
            .collect();
        assert_eq!(tracked_users, vec![expected_user.map(str::to_string)]);
    }
}

#[tokio::test]
async fn native_spreadsheet_creation_uses_shared_service_without_upload_or_markdown() {
    let tracker = RecordingMentionTracker::default();
    let creator = creator(&tracker);
    let project = uuid::Uuid::new_v4();
    let principal = CreationPrincipal::BotForUser {
        bot: bot_id::MACRO_AI_BOT_ID,
        user: MacroUserIdStr::try_from_email("owner@macro.com").unwrap(),
    };
    let result = creator
        .create_spreadsheet(
            &principal,
            NewDocumentMetadata::builder("Budget")
                .project_id(project)
                .build(),
        )
        .await
        .unwrap()
        .into_response();
    assert_eq!(result.file_type.as_deref(), Some("spreadsheet"));
    let calls = creator.document_service.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    let (called_principal, document) = &calls[0];
    assert_eq!(*called_principal, principal);
    assert_eq!(document.file_type, Some(FileType::Spreadsheet));
    assert_eq!(document.sha, crate::domain::models::EMPTY_SHA256);
    assert_eq!(document.document_name, "Budget");
    assert_eq!(document.project_id, Some(project));
    assert!(document.sub_type.is_none());
    assert!(tracker.calls().is_empty());
}

#[test]
fn link_share_defaults_to_the_team_default_unless_set_exactly() {
    use models_permissions::share_permission::access_level::AccessLevel;
    use models_permissions::share_permission::{LinkShare, LinkShareState};

    let document = NewDocumentMetadata::new("test").into_new_document(repo_kind());
    assert_eq!(document.initial_link_share, InitialLinkShare::EntityDefault);

    let state = LinkShareState::On {
        scope: LinkShare::Team,
        level: AccessLevel::View,
    };
    let document = NewDocumentMetadata::builder("description")
        .initial_link_share(state)
        .build()
        .into_new_document(repo_kind());
    assert_eq!(document.initial_link_share, InitialLinkShare::Exact(state));
}

#[test]
fn initiative_description_is_a_markdown_only_subtype_without_task_properties() {
    let err = NewPlainTextDocument::builder(NewDocumentMetadata::new("test"))
        .file_type(FileType::Txt)
        .text("hello")
        .markdown_subtype(MarkdownSubtype::InitiativeDescription)
        .build()
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "bad request: initiative descriptions must be markdown documents"
    );

    NewPlainTextDocument::builder(NewDocumentMetadata::new("test"))
        .file_type(FileType::Md)
        .text("# goals")
        .markdown_subtype(MarkdownSubtype::InitiativeDescription)
        .build()
        .unwrap();
    assert_eq!(
        RepoDocumentSubtype::MarkdownInitiativeDescription.sub_type(),
        Some(document_sub_type::DocumentSubType::InitiativeDescription)
    );
}

#[test]
fn new_plain_text_rejects_non_markdown_task() {
    let err = NewPlainTextDocument::builder(NewDocumentMetadata::new("test"))
        .file_type(FileType::Txt)
        .text("hello")
        .markdown_subtype(MarkdownSubtype::from_task_flag(true, None))
        .build()
        .unwrap_err();

    assert_eq!(
        err.to_string(),
        "bad request: tasks must be markdown documents"
    );
}

#[test]
fn new_plain_text_accepts_markdown_task() {
    NewPlainTextDocument::builder(NewDocumentMetadata::new("test"))
        .file_type(FileType::Md)
        .text("# hello")
        .task_flag(true, None)
        .build()
        .unwrap();
}

#[test]
fn task_flag_shares_only_when_a_team_was_resolved() {
    let team_id = uuid::Uuid::from_u128(7);
    for (resolved_team, expected_share) in [(None, false), (Some(team_id), true)] {
        let MarkdownSubtype::Task {
            share_with_team,
            team_id: numbering_team,
            property_values,
            pinned_property_definition_ids,
        } = MarkdownSubtype::from_task_flag(true, resolved_team)
        else {
            panic!("a task flag builds a task subtype");
        };
        assert_eq!(share_with_team, expected_share);
        assert_eq!(numbering_team, resolved_team);
        assert!(property_values.is_none());
        assert!(pinned_property_definition_ids.is_none());
    }
    assert!(matches!(
        MarkdownSubtype::from_task_flag(false, Some(team_id)),
        MarkdownSubtype::Note
    ));
}

/// A session that may not share numbers a task in its team without sharing
/// it, and a create request that omits `shareWithTeam` defaults to private.
#[tokio::test]
async fn a_session_that_may_not_share_makes_private_tasks() {
    use agent_correlation::context::{Attribution, scope_attribution};
    use agent_correlation::scope::SessionScope;

    let team_id = uuid::Uuid::from_u128(7);
    let parse = || -> CreateTaskRequest {
        serde_json::from_value(serde_json::json!({ "taskName": "task" })).unwrap()
    };
    assert!(parse().share_with_team);
    let no_send = Attribution {
        scope: Some(SessionScope::NoSend),
        ..Attribution::default()
    };
    scope_attribution(no_send, async {
        assert!(!parse().share_with_team);
        let MarkdownSubtype::Task {
            share_with_team,
            team_id: numbering_team,
            ..
        } = MarkdownSubtype::from_task_flag(true, Some(team_id))
        else {
            panic!("a task flag builds a task subtype");
        };
        assert!(!share_with_team);
        assert_eq!(numbering_team, Some(team_id));
    })
    .await;
}

#[test]
fn test_file_shas() {
    let hashes = file_shas(b"hello");
    assert_eq!(
        hashes.hex,
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
    );
    assert_eq!(
        hashes.base64,
        "LPJNul+wow4m6DsqxbninhsWHlwfp0JecwQzYpOLmCQ="
    );
}

#[tokio::test]
async fn native_canvas_creation_finishes_shared_content_without_uploading() {
    let tracker = RecordingMentionTracker::default();
    let creator = creator(&tracker);
    let created = creator
        .create_plain_text(
            &CreationPrincipal::User(owner()),
            NewPlainTextDocument::new(
                NewDocumentMetadata::new("Canvas"),
                FileType::Canvas,
                String::new(),
                MarkdownSubtype::Note,
            )
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        *creator.document_service.lifecycle.lock().unwrap(),
        vec!["create", "canvas_ready"]
    );
    assert!(created.response().document_response.presigned_url.is_none());
    assert_eq!(
        created
            .response()
            .document_response
            .document_metadata
            .content,
        crate::domain::content::DocumentContent::ready(
            crate::domain::content::DocumentContentLocation::SyncService
        )
    );
}

#[tokio::test]
async fn failed_native_canvas_creation_removes_its_metadata() {
    let tracker = RecordingMentionTracker::default();
    let lifecycle = Arc::new(Mutex::new(Vec::new()));
    let creator = DocumentCreator::new(
        FakeCreationService {
            fail_content_update: Arc::new(AtomicBool::new(true)),
            lifecycle: lifecycle.clone(),
            ..Default::default()
        },
        FakeMarkdownInitializer,
        FakeBytesUploader,
        &tracker,
    );
    let result = creator
        .create_canvas(
            &CreationPrincipal::User(owner()),
            NewDocumentMetadata::new("Canvas"),
        )
        .await;
    assert!(result.is_err());
    assert_eq!(
        *lifecycle.lock().unwrap(),
        vec!["create", "canvas_ready", "cleanup"]
    );
}

#[tokio::test]
async fn replay_safe_task_creates_once_and_keeps_acknowledged_edits() {
    let id = uuid::Uuid::now_v7();
    let lifecycle = Arc::new(Mutex::new(Vec::new()));
    let tracker = RecordingMentionTracker::default();
    let creator = DocumentCreator::new(
        FakeCreationService {
            lifecycle: lifecycle.clone(),
            ..Default::default()
        },
        RecordingMarkdownInitializer {
            lifecycle: lifecycle.clone(),
            received_pins: Arc::new(Mutex::new(Vec::new())),
            fail: false,
        },
        FakeBytesUploader,
        &tracker,
    );
    let principal = CreationPrincipal::User(owner());
    let mut task = task_document("Original");
    task.metadata = NewDocumentMetadata::builder("task").id(id).build();
    let created = creator
        .create_task_replay_safe(&principal, task.clone())
        .await
        .unwrap();
    assert_eq!(created.document_id(), id.to_string());
    assert_eq!(created.initial_snapshot(), Some([1, 2, 3].as_slice()));
    task.markdown = "Edited later".to_string();
    let replay = creator
        .create_task_replay_safe(&principal, task)
        .await
        .unwrap();
    assert_eq!(replay.document_id(), id.to_string());
    assert_eq!(replay.initial_snapshot(), None);
    assert_eq!(
        *lifecycle.lock().unwrap(),
        ["create", "initialize", "strict_properties", "content_ready"]
    );
    assert_eq!(creator.document_service.calls.lock().unwrap().len(), 1);
    assert_eq!(tracker.calls().len(), 1);
}

#[tokio::test]
async fn replay_safe_task_refuses_another_owner_or_subtype() {
    let id = uuid::Uuid::now_v7();
    let tracker = RecordingMentionTracker::default();
    let creator = creator(&tracker);
    let mut task = task_document("Original");
    task.metadata = NewDocumentMetadata::builder("task").id(id).build();
    creator
        .create_task_replay_safe(&CreationPrincipal::User(owner()), task.clone())
        .await
        .unwrap();
    assert!(matches!(
        creator
            .create_task_replay_safe(&team_bot(), task.clone())
            .await,
        Err(DocumentError::Conflict(_))
    ));
    creator.document_service.calls.lock().unwrap()[0].1.sub_type = None;
    assert!(matches!(
        creator
            .create_task_replay_safe(&CreationPrincipal::User(owner()), task)
            .await,
        Err(DocumentError::Conflict(_))
    ));
}

#[tokio::test]
async fn replay_safe_task_resumes_after_interrupted_initialization() {
    let id = uuid::Uuid::now_v7();
    let lifecycle = Arc::new(Mutex::new(Vec::new()));
    let tracker = RecordingMentionTracker::default();
    let creator = DocumentCreator::new(
        FakeCreationService {
            lifecycle: lifecycle.clone(),
            fail_content_update: Arc::new(AtomicBool::new(true)),
            ..Default::default()
        },
        RecordingMarkdownInitializer {
            lifecycle: lifecycle.clone(),
            received_pins: Arc::new(Mutex::new(Vec::new())),
            fail: false,
        },
        FakeBytesUploader,
        &tracker,
    );
    let principal = CreationPrincipal::User(owner());
    let mut task = task_document("Original");
    task.metadata = NewDocumentMetadata::builder("task").id(id).build();
    assert!(
        creator
            .create_task_replay_safe(&principal, task.clone())
            .await
            .is_err()
    );
    *creator.document_service.snapshot_exists.lock().unwrap() = true;
    // A failed content transition leaves the task pending, including its prior snapshot.
    creator
        .document_service
        .fail_content_update
        .store(false, Ordering::SeqCst);
    assert!(
        creator
            .create_task_replay_safe(&principal, task)
            .await
            .is_ok()
    );
    assert_eq!(creator.document_service.calls.lock().unwrap().len(), 1);
    assert_eq!(
        *lifecycle.lock().unwrap(),
        [
            "create",
            "initialize",
            "strict_properties",
            "content_ready",
            "strict_properties",
            "content_ready"
        ]
    );
}

#[tokio::test]
async fn replay_safe_task_does_not_acknowledge_failed_properties() {
    let id = uuid::Uuid::now_v7();
    let tracker = RecordingMentionTracker::default();
    let creator = DocumentCreator::new(
        FakeCreationService {
            fail_task_properties: Arc::new(AtomicBool::new(true)),
            ..Default::default()
        },
        FakeMarkdownInitializer,
        FakeBytesUploader,
        &tracker,
    );
    let mut task = task_document("Original");
    task.metadata = NewDocumentMetadata::builder("task").id(id).build();
    assert!(
        creator
            .create_task_replay_safe(&CreationPrincipal::User(owner()), task)
            .await
            .is_err()
    );
    assert!(!*creator.document_service.content_ready.lock().unwrap());
    assert_eq!(creator.document_service.calls.lock().unwrap().len(), 1);
}

#[cfg(feature = "markdown_init")]
#[tokio::test(start_paused = true)]
async fn an_awaited_markdown_creation_never_reads_ready_without_its_snapshot() {
    use crate::domain::ports::markdown::{MockLexicalSnapshotPort, MockSyncInitializeSnapshotPort};
    use crate::outbound::markdown_init::LexicalSyncMarkdownInitializer;

    let mut lexical = MockLexicalSnapshotPort::new();
    lexical
        .expect_markdown_to_loro_snapshot()
        .returning(|_, _| Box::pin(async { Ok(vec![1, 2, 3]) }));
    let mut sync = MockSyncInitializeSnapshotPort::new();
    sync.expect_initialize_from_snapshot()
        .returning(|_, _| Box::pin(async { Err(anyhow::anyhow!("sync-service unavailable")) }));
    let service = FakeCreationService::default();
    let lifecycle = service.lifecycle.clone();
    let tracker = RecordingMentionTracker::default();
    let creator = DocumentCreator::new(
        service,
        LexicalSyncMarkdownInitializer::new(lexical, sync),
        FakeBytesUploader,
        &tracker,
    );
    let document = NewMarkdownTextDocument {
        metadata: NewDocumentMetadata::new("Launch plan"),
        markdown: "# Launch plan".to_string(),
        subtype: MarkdownSubtype::Note,
    };

    let created = creator
        .create_markdown_text(&CreationPrincipal::User(owner()), document)
        .await;

    assert!(created.is_err());
    // The row is removed and never marked ready.
    assert_eq!(*lifecycle.lock().unwrap(), ["create", "cleanup"]);
}

/// Every span field and event value recorded while it is installed.
#[derive(Clone, Default)]
struct RecordedFields(Arc<Mutex<Vec<String>>>);

struct FieldText<'a>(&'a mut Vec<String>);

impl tracing::field::Visit for FieldText<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.push(format!("{}={value:?}", field.name()));
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for RecordedFields {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _: &tracing::span::Id,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        attrs.record(&mut FieldText(&mut self.0.lock().unwrap()));
    }

    fn on_record(
        &self,
        _: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        values.record(&mut FieldText(&mut self.0.lock().unwrap()));
    }

    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        event.record(&mut FieldText(&mut self.0.lock().unwrap()));
    }
}

#[tokio::test]
async fn an_import_pending_create_never_records_the_importing_user() {
    use tracing::instrument::WithSubscriber as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    let user = MacroUserIdStr::try_from("macro|span-probe@example.com".to_string()).unwrap();
    let principal = CreationPrincipal::User(user);
    let recorded = RecordedFields::default();
    let subscriber = tracing_subscriber::registry().with(recorded.clone());
    let tracker = RecordingMentionTracker::default();
    let creator = DocumentCreator::new(
        FakeCreationService::default(),
        FakeMarkdownInitializer,
        FakeBytesUploader,
        &tracker,
    );

    async {
        creator
            .create_markdown_text_pending(&principal, task_document("Body"))
            .await
            .unwrap();
        // The fake creation service hands out no upload URL, so the file
        // create stops after its span opened; that span is what is checked.
        let _ = creator
            .create_file_pending(
                &principal,
                NewDocumentMetadata::new("brief"),
                super::NonMarkdownFileType::new(FileType::Pdf).unwrap(),
                b"%PDF".to_vec(),
            )
            .await;
    }
    .with_subscriber(subscriber)
    .await;

    let fields = recorded.0.lock().unwrap();
    assert!(!fields.is_empty(), "the creates were traced");
    assert!(
        fields.iter().all(|field| !field.contains("span-probe")),
        "{fields:?}"
    );
}

/// A task whose Assignees name an in-app agent, with the agent in the Agent
/// property instead when it isn't.
fn task_assigned_to(assignee: &str) -> NewMarkdownTextDocument {
    use crate::domain::models::{ASSIGNEES_PROPERTY_ID, PropertyInput};
    use models_properties::EntityReference;
    use models_properties::api::requests::SetPropertyValue;

    let mut task = task_document("Do the assigned work");
    if let MarkdownSubtype::Task {
        property_values, ..
    } = &mut task.subtype
    {
        *property_values = Some(vec![PropertyInput {
            property_id: ASSIGNEES_PROPERTY_ID.to_owned(),
            value: SetPropertyValue::MultiEntityReference {
                references: vec![
                    EntityReference::new(owner().as_ref(), models_properties::EntityType::User),
                    EntityReference::new(assignee, models_properties::EntityType::User),
                ],
            },
        }]);
    }
    task
}

/// Creating a task with an agent in Assignees is refused before anything is
/// created, with the error a property write gives, rather than creating the
/// task and dropping the agent.
#[tokio::test]
async fn a_task_with_an_agent_in_assignees_is_refused_before_it_is_created() {
    let agent = bot_id::BotIdStr::from(BotId::TEST_A).to_string();
    for replay_safe in [false, true] {
        let lifecycle = Arc::new(Mutex::new(Vec::new()));
        let tracker = RecordingMentionTracker::default();
        let creator = DocumentCreator::new(
            FakeCreationService {
                lifecycle: lifecycle.clone(),
                ..Default::default()
            },
            RecordingMarkdownInitializer {
                lifecycle: lifecycle.clone(),
                received_pins: Arc::new(Mutex::new(Vec::new())),
                fail: false,
            },
            FakeBytesUploader,
            &tracker,
        );
        let principal = CreationPrincipal::User(owner());
        let mut task = task_assigned_to(&agent);
        let result = if replay_safe {
            task.metadata = NewDocumentMetadata::builder("task")
                .id(uuid::Uuid::now_v7())
                .build();
            creator
                .create_task_replay_safe(&principal, task)
                .await
                .map(drop)
        } else {
            creator
                .create_markdown_text(&principal, task)
                .await
                .map(drop)
        };
        let Err(DocumentError::BadRequest(message)) = result else {
            panic!("an agent in Assignees was accepted (replay safe: {replay_safe})");
        };
        assert_eq!(
            message,
            models_properties::api::requests::AGENTS_ARE_NOT_ASSIGNEES
        );
        assert!(
            lifecycle.lock().unwrap().is_empty(),
            "something was created"
        );
    }

    // People and agent teammates (person-like users) are still assignees.
    let tracker = RecordingMentionTracker::default();
    creator(&tracker)
        .create_markdown_text(
            &CreationPrincipal::User(owner()),
            task_assigned_to("macro|teammate@example.invalid"),
        )
        .await
        .unwrap();
}

/// A task whose properties are refused (an agent its creator may not use) is
/// removed again, and the caller hears why.
#[tokio::test]
async fn a_task_with_refused_properties_is_removed_and_refused() {
    let lifecycle = Arc::new(Mutex::new(Vec::new()));
    let tracker = RecordingMentionTracker::default();
    let creator = DocumentCreator::new(
        FakeCreationService {
            lifecycle: lifecycle.clone(),
            fail_task_properties: Arc::new(AtomicBool::new(true)),
            ..Default::default()
        },
        RecordingMarkdownInitializer {
            lifecycle: lifecycle.clone(),
            received_pins: Arc::new(Mutex::new(Vec::new())),
            fail: false,
        },
        FakeBytesUploader,
        &tracker,
    );
    let result = creator
        .create_markdown_text(
            &CreationPrincipal::User(owner()),
            task_document("Do the assigned work"),
        )
        .await;
    assert!(
        matches!(&result, Err(DocumentError::BadRequest(reason)) if reason == "You can't use that agent"),
        "{:?}",
        result.map(drop)
    );
    assert_eq!(lifecycle.lock().unwrap().last(), Some(&"cleanup"));
    assert!(tracker.calls().is_empty());
}

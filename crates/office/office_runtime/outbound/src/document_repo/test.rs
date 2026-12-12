use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use documents_core::content::{DocumentContent, DocumentContentLocation};
use documents_core::models::{
    BranchNameContext, CopyDocumentRepoArgs, CreateDocumentRepoArgs, DocumentError,
    DocumentTeamShare, EditDocumentRepoArgs, EmailImportRepoOutcome, ImportEmailAttachmentRepoArgs,
    OwnerTeam, TeamTaskMetadata, TeamTaskNumber,
};
use documents_core::ports::DocumentRepo;
use documents_core::skill_description::SkillDescription;
use entity_kind::{Entity, EntityAppearance};
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use office_runtime_core::{OfficeDocumentRepoPort, OfficeRuntimeError};
use permissions_types::share_permission::SharePermissionV2;
use permissions_types::share_permission::team_share::{AuthorizedTeamShareCommand, TeamShareFacts};
use shared_types::document::{DocumentBasic, DocumentMetadata};
use uuid::Uuid;

use super::DocumentsCoreOfficeRepo;

#[derive(Clone, Default)]
struct FakeInnerDocumentRepo {
    basics: Arc<Mutex<HashMap<String, DocumentBasic>>>,
    persisted_content: Arc<Mutex<HashMap<String, DocumentContent>>>,
    legacy_uploaded: Arc<Mutex<HashMap<String, (i64, bool)>>>,
    forced_error: Arc<Mutex<Option<ForcedRepoError>>>,
}

#[derive(Clone)]
enum ForcedRepoError {
    DocumentNotFound,
    WrappedRowNotFound,
    BackendFailure,
}

impl FakeInnerDocumentRepo {
    fn insert(
        &self,
        basic: DocumentBasic,
        content: Option<DocumentContent>,
        uploaded: Option<bool>,
    ) {
        let id = basic.document_id.clone();
        self.basics.lock().expect("lock").insert(id.clone(), basic);
        if let Some(content) = content {
            self.persisted_content
                .lock()
                .expect("lock")
                .insert(id.clone(), content);
        }
        if let Some(uploaded) = uploaded {
            self.legacy_uploaded
                .lock()
                .expect("lock")
                .insert(id, (1, uploaded));
        }
    }

    fn set_forced_error(&self, err: Option<ForcedRepoError>) {
        *self.forced_error.lock().expect("lock") = err;
    }

    fn forced_anyhow_error(&self) -> Option<anyhow::Error> {
        self.forced_error
            .lock()
            .expect("lock")
            .clone()
            .map(|kind| match kind {
                ForcedRepoError::DocumentNotFound => {
                    anyhow::Error::new(DocumentError::NotFound("doc".to_owned()))
                }
                ForcedRepoError::WrappedRowNotFound => {
                    anyhow::Error::new(sqlx::Error::RowNotFound).context("wrapped row lookup")
                }
                ForcedRepoError::BackendFailure => anyhow::anyhow!("database connection lost"),
            })
    }
}

impl DocumentRepo for FakeInnerDocumentRepo {
    type Err = anyhow::Error;

    async fn set_appearance(
        &self,
        _document_id: &str,
        _update: &activity_core::AppearanceUpdate,
    ) -> Result<Option<EntityAppearance>, Self::Err> {
        unimplemented!()
    }

    async fn get_document_metadata(
        &self,
        _document_id: &str,
    ) -> Result<DocumentMetadata, Self::Err> {
        unimplemented!()
    }

    async fn get_user_view_location(
        &self,
        _user_id: &str,
        _document_id: &str,
    ) -> Result<Option<String>, Self::Err> {
        unimplemented!()
    }

    async fn get_basic_document(&self, document_id: &str) -> Result<DocumentBasic, Self::Err> {
        if let Some(err) = self.forced_anyhow_error() {
            return Err(err);
        }
        self.basics
            .lock()
            .expect("lock")
            .get(document_id)
            .cloned()
            .ok_or_else(|| anyhow::Error::new(sqlx::Error::RowNotFound))
    }

    async fn get_user_name(
        &self,
        _user_id: &str,
    ) -> Result<(Option<String>, Option<String>), Self::Err> {
        unimplemented!()
    }

    async fn soft_delete_document(&self, _document_id: &str) -> Result<(), Self::Err> {
        unimplemented!()
    }

    async fn mark_document_uploaded(&self, _document_id: &str) -> Result<(), Self::Err> {
        unimplemented!()
    }

    async fn get_persisted_document_content(
        &self,
        document_id: &str,
    ) -> Result<Option<DocumentContent>, Self::Err> {
        Ok(self
            .persisted_content
            .lock()
            .expect("lock")
            .get(document_id)
            .cloned())
    }

    async fn set_document_content(
        &self,
        document_id: &str,
        content: DocumentContent,
    ) -> Result<(), Self::Err> {
        if let Some(err) = self.forced_anyhow_error() {
            return Err(err);
        }
        if !self.basics.lock().expect("lock").contains_key(document_id) {
            return Err(anyhow::Error::new(sqlx::Error::RowNotFound));
        }
        self.persisted_content
            .lock()
            .expect("lock")
            .insert(document_id.to_owned(), content);
        Ok(())
    }

    async fn ready_imported_document(
        &self,
        _document_id: &str,
        _edited_at: chrono::DateTime<Utc>,
    ) -> Result<(), Self::Err> {
        unimplemented!()
    }

    async fn get_latest_document_version_id(
        &self,
        document_id: &str,
    ) -> Result<(i64, bool), Self::Err> {
        self.legacy_uploaded
            .lock()
            .expect("lock")
            .get(document_id)
            .copied()
            .ok_or_else(|| anyhow::Error::new(sqlx::Error::RowNotFound))
    }

    async fn get_document_version_id(&self, document_id: &str) -> Result<(i64, bool), Self::Err> {
        self.legacy_uploaded
            .lock()
            .expect("lock")
            .get(document_id)
            .copied()
            .ok_or_else(|| anyhow::Error::new(sqlx::Error::RowNotFound))
    }

    async fn get_document_shas(&self, _document_version_id: i64) -> Result<Vec<String>, Self::Err> {
        unimplemented!()
    }

    async fn get_document_shas_by_document_id(
        &self,
        _document_id: &str,
    ) -> Result<Vec<String>, Self::Err> {
        unimplemented!()
    }

    async fn get_document_text(&self, _document_id: &str) -> Result<String, Self::Err> {
        unimplemented!()
    }

    async fn create_document(
        &self,
        _args: CreateDocumentRepoArgs,
        _share_permission: SharePermissionV2,
    ) -> Result<DocumentMetadata, DocumentError> {
        unimplemented!()
    }

    async fn import_email_attachment_document(
        &self,
        _args: ImportEmailAttachmentRepoArgs,
        _share_permission: SharePermissionV2,
    ) -> Result<EmailImportRepoOutcome, DocumentError> {
        unimplemented!()
    }

    async fn get_owner_team(&self, _owner: &Owner) -> Result<Option<OwnerTeam>, Self::Err> {
        unimplemented!()
    }

    async fn update_upload_job(&self, _document_id: &str, _job_id: &str) -> Result<(), Self::Err> {
        unimplemented!()
    }

    async fn edit_document(&self, _args: EditDocumentRepoArgs) -> Result<(), DocumentError> {
        unimplemented!()
    }

    async fn update_document_modified(&self, _document_id: &str) -> Result<(), Self::Err> {
        unimplemented!()
    }

    async fn update_project_modified(&self, _project_id: &str) -> Result<(), Self::Err> {
        unimplemented!()
    }

    async fn extend_project_dates(
        &self,
        _project_id: &str,
        _created_at: chrono::DateTime<Utc>,
        _updated_at: chrono::DateTime<Utc>,
    ) -> Result<(), Self::Err> {
        unimplemented!()
    }

    async fn delete_document_by_id(&self, _document_id: &str) -> Result<(), Self::Err> {
        unimplemented!()
    }

    async fn get_team_ids_for_user(&self, _user_id: &str) -> Result<Vec<Uuid>, Self::Err> {
        unimplemented!()
    }

    async fn get_team_task_metadata(
        &self,
        _document_id: &str,
    ) -> Result<Option<TeamTaskMetadata>, Self::Err> {
        unimplemented!()
    }

    async fn get_team_task_number(
        &self,
        _document_id: &str,
    ) -> Result<Option<TeamTaskNumber>, Self::Err> {
        unimplemented!()
    }

    async fn get_document_id_by_team_task_number(
        &self,
        _team_id: &Uuid,
        _task_num: i32,
    ) -> Result<Option<String>, Self::Err> {
        unimplemented!()
    }

    async fn get_branch_name_context(
        &self,
        _document_id: &str,
        _user_id: &str,
    ) -> Result<BranchNameContext, Self::Err> {
        unimplemented!()
    }

    async fn get_task_github_pull_request_keys(
        &self,
        _task_short_id: &str,
    ) -> Result<Vec<String>, Self::Err> {
        unimplemented!()
    }

    async fn get_github_pull_request_task_links(
        &self,
        _github_keys: &[String],
    ) -> Result<Vec<(String, String)>, Self::Err> {
        unimplemented!()
    }

    async fn get_team_share_facts(
        &self,
        _document_id: &str,
    ) -> Result<TeamShareFacts, DocumentError> {
        unimplemented!()
    }

    async fn get_team_share(&self, _document_id: &str) -> Result<DocumentTeamShare, DocumentError> {
        unimplemented!()
    }

    async fn set_team_share(
        &self,
        _command: AuthorizedTeamShareCommand,
    ) -> Result<DocumentTeamShare, DocumentError> {
        unimplemented!()
    }

    async fn get_skill_descriptions(
        &self,
        _document_ids: &[String],
    ) -> Result<HashMap<String, SkillDescription>, Self::Err> {
        unimplemented!()
    }

    async fn set_skill_description(
        &self,
        _document_id: &str,
        _description: &SkillDescription,
    ) -> Result<(), Self::Err> {
        unimplemented!()
    }

    async fn get_document_metadata_at_version(
        &self,
        _document_id: &str,
        _version_id: i64,
    ) -> Result<DocumentMetadata, Self::Err> {
        unimplemented!()
    }

    async fn get_project_owner(
        &self,
        _project_id: &str,
    ) -> Result<MacroUserIdStr<'static>, Self::Err> {
        unimplemented!()
    }

    async fn get_project_name(&self, _project_id: &str) -> Result<String, Self::Err> {
        unimplemented!()
    }

    async fn get_project_children(
        &self,
        _project_id: &str,
    ) -> Result<Vec<Entity<'static>>, Self::Err> {
        unimplemented!()
    }

    async fn copy_document(
        &self,
        _args: CopyDocumentRepoArgs,
        _share_permission: SharePermissionV2,
    ) -> Result<DocumentMetadata, Self::Err> {
        unimplemented!()
    }

    async fn copy_pdf_parts(
        &self,
        _new_document_id: &str,
        _original_document_id: &str,
    ) -> Result<(), Self::Err> {
        unimplemented!()
    }
}

fn basic_doc(id: &str, owner: Owner, file_type: &str, deleted: bool) -> DocumentBasic {
    DocumentBasic {
        document_id: id.to_owned(),
        document_name: "Deck".to_owned(),
        owner,
        file_type: Some(file_type.to_owned()),
        sub_type: None,
        branched_from_id: None,
        branched_from_version_id: None,
        document_family_id: None,
        project_id: None,
        deleted_at: deleted.then(Utc::now),
    }
}

#[tokio::test]
async fn loads_team_and_user_docs_derives_legacy_content_skips_deleted_and_marks_synced() {
    let inner = FakeInnerDocumentRepo::default();
    let team_owner = Owner::Team(Uuid::new_v4());
    let user_owner =
        Owner::User(MacroUserIdStr::try_from_email("owner@example.com").expect("valid"));

    // Team-owned PPTX with no persisted content yet -> derives ObjectStorage from legacy uploaded=true.
    inner.insert(
        basic_doc("team-pptx", team_owner.clone(), "pptx", false),
        None,
        Some(true),
    );
    // Soft-deleted document -> treated as None (not found).
    inner.insert(
        basic_doc("deleted-docx", user_owner, "docx", true),
        Some(DocumentContent::ready(
            DocumentContentLocation::DocxBomParts,
        )),
        Some(true),
    );

    let adapter = DocumentsCoreOfficeRepo::new(inner);

    let team_rec = adapter
        .get_document("team-pptx")
        .await
        .expect("get team doc")
        .expect("present");
    assert_eq!(team_rec.owner, team_owner);
    assert_eq!(
        team_rec.content,
        DocumentContent::ready(DocumentContentLocation::ObjectStorage)
    );

    assert!(
        adapter
            .get_document("deleted-docx")
            .await
            .expect("deleted lookup")
            .is_none()
    );
    assert!(
        adapter
            .get_document("missing-id")
            .await
            .expect("missing lookup")
            .is_none()
    );

    adapter.mark_synced("team-pptx").await.expect("mark synced");
    let updated = adapter
        .get_document("team-pptx")
        .await
        .expect("reload")
        .expect("present");
    assert_eq!(
        updated.content,
        DocumentContent::ready(DocumentContentLocation::SyncService)
    );

    let err = adapter
        .mark_synced("missing-id")
        .await
        .expect_err("missing mark_synced");
    assert!(matches!(err, OfficeRuntimeError::NotFound));
}

#[tokio::test]
async fn classifies_document_not_found_wrapped_row_not_found_and_backend_errors() {
    let inner = FakeInnerDocumentRepo::default();
    let adapter = DocumentsCoreOfficeRepo::new(inner.clone());

    // DocumentError::NotFound -> get_document returns Ok(None), mark_synced returns NotFound.
    inner.set_forced_error(Some(ForcedRepoError::DocumentNotFound));
    assert!(
        adapter
            .get_document("doc-1")
            .await
            .expect("DocumentError::NotFound maps to None")
            .is_none()
    );
    assert!(matches!(
        adapter.mark_synced("doc-1").await,
        Err(OfficeRuntimeError::NotFound)
    ));

    // Wrapped sqlx::Error::RowNotFound -> get_document returns Ok(None), mark_synced returns NotFound.
    inner.set_forced_error(Some(ForcedRepoError::WrappedRowNotFound));
    assert!(
        adapter
            .get_document("doc-1")
            .await
            .expect("wrapped RowNotFound maps to None")
            .is_none()
    );
    assert!(matches!(
        adapter.mark_synced("doc-1").await,
        Err(OfficeRuntimeError::NotFound)
    ));

    // Non-NotFound database failure -> Backend error on both get_document and mark_synced.
    inner.set_forced_error(Some(ForcedRepoError::BackendFailure));
    assert!(matches!(
        adapter.get_document("doc-1").await,
        Err(OfficeRuntimeError::Backend(_))
    ));
    assert!(matches!(
        adapter.mark_synced("doc-1").await,
        Err(OfficeRuntimeError::Backend(_))
    ));
}

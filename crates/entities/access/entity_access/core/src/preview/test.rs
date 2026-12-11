use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use macro_user_id::cowlike::CowLike;
use uuid::Uuid;

use super::*;
use crate::models::{
    AccessLevel, BotAccessScope, BotId, CallChannelInfo, Entity, EntityAccessReceipt,
    EntityPermission, RequiredPermission, TeamRole, UserTeamInfo,
};

const OWNER: &str = "macro|owner@example.com";
const READER: &str = "macro|reader@example.com";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn candidate<'a>(entity_id: &'a str, owner: &str) -> PreviewCandidate<'a> {
    PreviewCandidate {
        entity_id,
        owner: Owner::from_principal_str(owner).ok(),
    }
}

/// A viewer (`None` for public by link) and an entity id.
type Lookup = (Option<String>, String);

/// Grants by (viewer, entity id); `None` viewer is public by link.
#[derive(Clone, Default)]
struct FakeAccess {
    grants: HashMap<Lookup, AccessLevel>,
    errors: HashMap<String, fn() -> AccessError>,
    /// Each single lookup: viewer and entity id.
    lookups: Arc<Mutex<Vec<Lookup>>>,
    /// Each batched document lookup's ids.
    document_batches: Arc<Mutex<Vec<Vec<String>>>>,
}

impl FakeAccess {
    fn grant(mut self, viewer: Option<&str>, entity_id: &str, level: AccessLevel) -> Self {
        self.grants
            .insert((viewer.map(str::to_owned), entity_id.to_owned()), level);
        self
    }

    fn fail(mut self, entity_id: &str, error: fn() -> AccessError) -> Self {
        self.errors.insert(entity_id.to_owned(), error);
        self
    }

    fn level(
        &self,
        viewer: Option<&str>,
        entity_id: &str,
    ) -> Result<Option<AccessLevel>, AccessError> {
        if let Some(error) = self.errors.get(entity_id) {
            return Err(error());
        }
        Ok(self
            .grants
            .get(&(viewer.map(str::to_owned), entity_id.to_owned()))
            .copied())
    }

    fn lookups(&self) -> Vec<Lookup> {
        let mut lookups = self.lookups.lock().unwrap().clone();
        lookups.sort();
        lookups
    }
}

fn unused() -> AccessError {
    AccessError::internal("not used by previews")
}

impl EntityAccessService for FakeAccess {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(unused())
    }

    async fn generate_document_view_access_receipts(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        document_ids: &[String],
    ) -> Result<HashMap<String, EntityAccessReceipt<crate::models::ViewAccessLevel>>, AccessError>
    {
        self.document_batches
            .lock()
            .unwrap()
            .push(document_ids.to_vec());
        let mut receipts = HashMap::new();
        for document_id in document_ids {
            match self.level(Some(user_id.as_ref()), document_id) {
                Ok(Some(access_level)) => {
                    receipts.insert(
                        document_id.clone(),
                        EntityAccessReceipt::try_new_authenticated_user(
                            MacroUserIdStr(user_id.clone().into_owned()),
                            Entity {
                                entity_id: document_id.clone(),
                                entity_type: EntityType::Document,
                            },
                            EntityPermission::AccessLevel { access_level },
                        )?,
                    );
                }
                Ok(None)
                | Err(
                    AccessError::Unauthorized
                    | AccessError::UnauthorizedWithMessage(_)
                    | AccessError::NotFound(_)
                    | AccessError::BadRequest(_),
                ) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(receipts)
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(unused())
    }

    async fn get_access_level(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        let viewer = user_id.map(|user| user.as_ref().to_owned());
        self.lookups
            .lock()
            .unwrap()
            .push((viewer.clone(), entity_id.to_owned()));
        self.level(viewer.as_deref(), entity_id)
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(unused())
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(unused())
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        Err(unused())
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        Err(unused())
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Err(unused())
    }

    async fn is_accessor(
        &self,
        _principal_id: &str,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<bool, AccessError> {
        Err(unused())
    }

    async fn get_users_by_entity_uncached(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Err(unused())
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Err(unused())
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Err(unused())
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        Ok(None)
    }
}

fn ids(ids: &[&str]) -> HashSet<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[tokio::test]
async fn internal_service_sees_every_item_without_lookups() {
    let access = FakeAccess::default();
    let candidates = [candidate("private", OWNER), candidate("other", READER)];

    let viewable = viewable_preview_ids(
        &access,
        PreviewViewer::Internal,
        EntityType::Chat,
        &candidates,
    )
    .await
    .unwrap();

    assert_eq!(viewable, ids(&["private", "other"]));
    assert!(access.lookups().is_empty());
}

#[tokio::test]
async fn anonymous_caller_sees_only_items_public_by_link() {
    let access = FakeAccess::default()
        .grant(None, "public", AccessLevel::View)
        .grant(Some(READER), "shared", AccessLevel::Edit);
    let candidates = [
        candidate("public", OWNER),
        candidate("shared", OWNER),
        candidate("private", OWNER),
    ];

    let viewable = viewable_preview_ids(
        &access,
        PreviewViewer::Anonymous,
        EntityType::Chat,
        &candidates,
    )
    .await
    .unwrap();

    assert_eq!(viewable, ids(&["public"]));
    assert_eq!(
        access.lookups(),
        vec![
            (None, "private".to_owned()),
            (None, "public".to_owned()),
            (None, "shared".to_owned()),
        ]
    );
}

#[tokio::test]
async fn anonymous_documents_are_checked_one_by_one_as_public() {
    let access = FakeAccess::default().grant(None, "public", AccessLevel::View);
    let candidates = [candidate("public", OWNER), candidate("private", OWNER)];

    let viewable = viewable_preview_ids(
        &access,
        PreviewViewer::Anonymous,
        EntityType::Document,
        &candidates,
    )
    .await
    .unwrap();

    assert_eq!(viewable, ids(&["public"]));
    assert!(access.document_batches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn user_sees_owned_and_granted_items_only() {
    let reader = user(READER);
    let access = FakeAccess::default()
        .grant(Some(READER), "shared", AccessLevel::View)
        .grant(None, "public", AccessLevel::View)
        .grant(Some(READER), "public", AccessLevel::View);
    let candidates = [
        candidate("mine", READER),
        candidate("shared", OWNER),
        candidate("public", OWNER),
        candidate("private", OWNER),
    ];

    let viewable = viewable_preview_ids(
        &access,
        PreviewViewer::User(&reader),
        EntityType::Project,
        &candidates,
    )
    .await
    .unwrap();

    assert_eq!(viewable, ids(&["mine", "shared", "public"]));
    // The recorded owner needs no lookup.
    assert_eq!(
        access.lookups(),
        vec![
            (Some(READER.to_owned()), "private".to_owned()),
            (Some(READER.to_owned()), "public".to_owned()),
            (Some(READER.to_owned()), "shared".to_owned()),
        ]
    );
}

#[tokio::test]
async fn user_documents_are_checked_in_one_batch() {
    let reader = user(READER);
    let access = FakeAccess::default().grant(Some(READER), "shared", AccessLevel::Comment);
    let candidates = [
        candidate("mine", READER),
        candidate("shared", OWNER),
        candidate("private", OWNER),
    ];

    let viewable = viewable_preview_ids(
        &access,
        PreviewViewer::User(&reader),
        EntityType::Document,
        &candidates,
    )
    .await
    .unwrap();

    assert_eq!(viewable, ids(&["mine", "shared"]));
    let batches = access.document_batches.lock().unwrap().clone();
    assert_eq!(batches.len(), 1);
    assert_eq!(
        batches[0].iter().cloned().collect::<HashSet<_>>(),
        ids(&["shared", "private"])
    );
    assert!(access.lookups().is_empty());
}

#[tokio::test]
async fn owner_by_another_principal_kind_is_not_the_user() {
    let reader = user(READER);
    let access = FakeAccess::default();
    let candidates = [
        PreviewCandidate {
            entity_id: "team-owned",
            owner: Some(Owner::Team(Uuid::nil())),
        },
        PreviewCandidate {
            entity_id: "unparsed-owner",
            owner: None,
        },
    ];

    let viewable = viewable_preview_ids(
        &access,
        PreviewViewer::User(&reader),
        EntityType::Chat,
        &candidates,
    )
    .await
    .unwrap();

    assert!(viewable.is_empty());
}

#[tokio::test]
async fn refused_and_malformed_items_are_left_out() {
    let access = FakeAccess::default()
        .grant(None, "public", AccessLevel::View)
        .fail("not-a-uuid", || {
            AccessError::BadRequest("Invalid chat ID format")
        })
        .fail("gone", || AccessError::NotFound("chat"))
        .fail("refused", || AccessError::Unauthorized);
    let candidates = [
        candidate("public", OWNER),
        candidate("not-a-uuid", OWNER),
        candidate("gone", OWNER),
        candidate("refused", OWNER),
    ];

    let viewable = viewable_preview_ids(
        &access,
        PreviewViewer::Anonymous,
        EntityType::Chat,
        &candidates,
    )
    .await
    .unwrap();

    assert_eq!(viewable, ids(&["public"]));
}

#[tokio::test]
async fn failed_check_fails_the_batch() {
    let access = FakeAccess::default()
        .grant(None, "public", AccessLevel::View)
        .fail("broken", || AccessError::internal("database unavailable"));
    let candidates = [candidate("public", OWNER), candidate("broken", OWNER)];

    let result = viewable_preview_ids(
        &access,
        PreviewViewer::Anonymous,
        EntityType::Chat,
        &candidates,
    )
    .await;

    assert!(matches!(result, Err(AccessError::Internal(_))));
}

#[test]
fn only_a_caller_with_no_credential_cannot_tell_missing_items() {
    let reader = user(READER);
    assert!(!PreviewViewer::Anonymous.sees_missing_items());
    assert!(PreviewViewer::User(&reader).sees_missing_items());
    assert!(PreviewViewer::Internal.sees_missing_items());
}

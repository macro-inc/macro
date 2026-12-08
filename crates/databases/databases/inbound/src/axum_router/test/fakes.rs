//! The router's collaborators, just enough to drive a request: a `valid`
//! bearer token, one fixed grant, and a service recording applied batches.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::routing::post;

use databases_types::{ColumnKind, OpResult};
use entity_access_core::ports::EntityAccessService;
use macro_user_id::lowercased::Lowercase;
use macro_user_id::user_id::{MacroUserId, MacroUserIdStr};
use permissions_types::share_permission::{SharePermissionV2, UpdateSharePermissionRequestV2};
use rootcause::Report;
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::BotAccessScope, entity_access_core::models::BotId,
    entity_access_core::models::CallChannelInfo, entity_access_core::models::EditAccessLevel,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType, entity_access_core::models::OwnerAccessLevel,
    entity_access_core::models::RequiredPermission, entity_access_core::models::TeamRole,
    entity_access_core::models::UserTeamInfo, entity_access_core::models::ViewAccessLevel,
};
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::ValidatedIdentity,
    macro_authorization_core::ports::JwtValidator,
    macro_authorization_core::ports::NoBotAuthorizer,
    macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
};

use crate::axum_router::casts::column_conversion_handler;
use crate::axum_router::ops::apply_ops_handler;
use crate::axum_router::{DatabasesRouterState, databases_router};
use databases_core::models::{
    Awareness, ColumnCast, ColumnConversion, ColumnId, CreateDatabase, Database, DatabaseDetail,
    DatabaseError, DatabaseId, InferColumnType, InferColumnTypeOutcome, ListedDatabase, OpBatch,
    QueryDefinition, QueryId, SavedQuery, SavedQueryError, Table, TableId, Viewer,
};
use databases_core::ports::DatabasesService;
use databases_core::sharing::DatabaseSharingService;
use databases_core::transfer::{DatabaseTransferService, ImportTable};

pub(super) const USER: &str = "macro|ops-router@macro.com";
pub(super) const AGENT: BotId = bot_id::MACRO_AI_BOT_ID;

/// Accepts the bearer token `valid` as [`USER`], and `agent`: [`USER`]'s SDK
/// token carrying [`AGENT`]'s attribution, as code mode mints.
#[derive(Clone, Copy)]
struct ValidToken;

impl JwtValidator for ValidToken {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        let (origin, agent_id) = match jwt {
            "valid" => (
                macro_authorization_core::models::CredentialOrigin::Session,
                None,
            ),
            "agent" => (
                macro_authorization_core::models::CredentialOrigin::MacroApiJwt,
                Some(AGENT),
            ),
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(macro_authorization_core::models::ValidatedCredential {
            origin,
            identity: ValidatedIdentity {
                agent_id,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: USER.to_string(),
                fusion_user_id: "fusion-ops-router".to_string(),
                organization_id: None,
                permissions: None,
            },
        })
    }
}

type Authorization = MacroAuthorizationServiceImpl<ValidToken>;

fn authorization_state() -> MacroAuthorizationState<Authorization> {
    MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
        ValidToken,
        InternalAuthConfig {
            api_key: "ops-router-internal-key".to_string(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    )))
}

/// The ops route alone, for a caller holding `level` on every database, and
/// the service behind it.
pub(super) fn ops_router(level: AccessLevel) -> (Router, Arc<RecordingService>) {
    let service = Arc::new(RecordingService::default());
    let state = DatabasesRouterState::new(
        service.clone(),
        Arc::new(GrantingAccess(level)),
        authorization_state(),
    );
    let router = Router::new()
        .route(
            "/{id}/ops",
            post(apply_ops_handler::<RecordingService, GrantingAccess, Authorization>),
        )
        .with_state(state);
    (router, service)
}

pub(super) fn appearance_router(level: AccessLevel) -> (Router, Arc<RecordingService>) {
    let service = Arc::new(RecordingService::default());
    let state = DatabasesRouterState::new(
        service.clone(),
        Arc::new(GrantingAccess(level)),
        authorization_state(),
    );
    (databases_router(state), service)
}

/// The conversion route alone, for a caller holding `level` on every
/// database, and the service behind it.
pub(super) fn conversion_router(level: AccessLevel) -> (Router, Arc<RecordingService>) {
    let service = Arc::new(RecordingService::default());
    let state = DatabasesRouterState::new(
        service.clone(),
        Arc::new(GrantingAccess(level)),
        authorization_state(),
    );
    let router = Router::new()
        .route(
            "/{id}/tables/{table_id}/columns/{column_id}/conversion",
            post(column_conversion_handler::<RecordingService, GrantingAccess, Authorization>),
        )
        .with_state(state);
    (router, service)
}

/// The duplicate route alone, for a caller holding `level` on every
/// database, and the service behind it.
pub(super) fn duplicate_router(level: AccessLevel) -> (Router, Arc<RecordingService>) {
    let service = Arc::new(RecordingService::default());
    let state = DatabasesRouterState::new(
        service.clone(),
        Arc::new(GrantingAccess(level)),
        authorization_state(),
    );
    let router = Router::new()
        .route(
            "/{id}/duplicate",
            post(
                super::super::duplicate::duplicate_database_handler::<
                    RecordingService,
                    GrantingAccess,
                    Authorization,
                >,
            ),
        )
        .with_state(state);
    (router, service)
}

/// The create route alone, and the service behind it.
pub(super) fn create_router() -> (Router, Arc<RecordingService>) {
    let service = Arc::new(RecordingService::default());
    let state = DatabasesRouterState::new(
        service.clone(),
        Arc::new(GrantingAccess(AccessLevel::Owner)),
        authorization_state(),
    );
    let router = Router::new()
        .route(
            "/",
            post(
                super::super::create_database_handler::<
                    RecordingService,
                    GrantingAccess,
                    Authorization,
                >,
            ),
        )
        .with_state(state);
    (router, service)
}

/// Every databases route, for a caller holding `level` on every database.
pub(super) fn full_router(level: AccessLevel) -> Router {
    databases_router::<RecordingService, GrantingAccess, Authorization, ()>(
        DatabasesRouterState::new(
            Arc::new(RecordingService::default()),
            Arc::new(GrantingAccess(level)),
            authorization_state(),
        ),
    )
}

/// Grants every caller the one level it holds.
#[derive(Clone)]
struct GrantingAccess(AccessLevel);

impl EntityAccessService for GrantingAccess {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unimplemented!("the database extractor reads the permission instead")
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unimplemented!("no bot calls the ops route here")
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        Ok(Some(self.0))
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Ok(self.0)
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        Ok(EntityPermission::AccessLevel {
            access_level: self.0,
        })
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        unimplemented!("databases are not CRM entities")
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Ok(Vec::new())
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Ok(None)
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Ok(None)
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        Ok(None)
    }
}

/// A duplicate asked for: the source, the owner, the acting agent and the
/// name.
pub(super) type Duplicate = (String, String, Option<BotId>, Option<String>);

/// Records the batches that reached it, and answers each with no results,
/// or with `refusal` when one is set; records the conversions asked for and
/// answers each with `conversion`. The routes under test call nothing else.
#[derive(Default)]
pub(super) struct RecordingService {
    pub(super) applied: Mutex<Vec<OpBatch>>,
    pub(super) refusal: Mutex<Option<DatabaseError>>,
    pub(super) conversions: Mutex<Vec<(TableId, ColumnId, ColumnKind)>>,
    pub(super) conversion: Mutex<Option<ColumnConversion>>,
    pub(super) appearances: Mutex<Vec<entity_kind::EntityAppearance>>,
    /// Every duplicate asked for: source, owner, acting bot, and name.
    pub(super) duplicates: Mutex<Vec<Duplicate>>,
    /// Every create asked for, with the id the client chose, if it did.
    pub(super) creates: Mutex<Vec<CreateDatabase>>,
    pub(super) create_ids: Mutex<Vec<Option<DatabaseId>>>,
}

impl databases_core::ports::DatabasesProjectService for RecordingService {
    async fn create_database_with_id(
        &self,
        id: DatabaseId,
        command: CreateDatabase,
    ) -> Result<Database, DatabaseError> {
        self.create_ids.lock().unwrap().push(Some(id));
        let database = self.create(command);
        Ok(Database { id, ..database })
    }

    async fn create_database_in_project(
        &self,
        _: DatabaseId,
        _: CreateDatabase,
        _: EntityAccessReceipt<entity_access_core::models::OwnerAccessLevel>,
    ) -> Result<Database, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
}

impl RecordingService {
    fn create(&self, command: CreateDatabase) -> Database {
        self.creates.lock().unwrap().push(command.clone());
        Database {
            id: DatabaseId::from_uuid(Uuid::from_u128(0xc4ea)),
            name: command.name,
            owner_id: command.owner_id.to_string(),
            appearance: None,
            created_at: chrono::DateTime::UNIX_EPOCH,
            trashed_at: None,
            project_id: None,
        }
    }
}

const ONLY_OPS: &str = "the routes under test call only apply_ops and column_conversion";

impl DatabasesService for RecordingService {
    async fn set_appearance(
        &self,
        _receipt: EntityAccessReceipt<EditAccessLevel>,
        appearance: entity_kind::EntityAppearance,
    ) -> Result<entity_kind::EntityAppearance, DatabaseError> {
        self.appearances.lock().unwrap().push(appearance.clone());
        Ok(appearance)
    }
    async fn apply_ops(
        &self,
        _receipt: EntityAccessReceipt<EditAccessLevel>,
        _viewer: Viewer,
        batch: OpBatch,
    ) -> Result<Vec<OpResult>, DatabaseError> {
        self.applied.lock().unwrap().push(batch);
        match self.refusal.lock().unwrap().take() {
            Some(refusal) => Err(refusal),
            None => Ok(Vec::new()),
        }
    }

    async fn apply_ops_with_changes(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        viewer: Viewer,
        batch: OpBatch,
    ) -> Result<databases_core::models::AppliedOps, DatabaseError> {
        let results = self.apply_ops(receipt, viewer, batch).await?;
        Ok(databases_core::models::AppliedOps {
            results,
            changes: Vec::new(),
        })
    }

    async fn undo_change(
        &self,
        _receipt: EntityAccessReceipt<EditAccessLevel>,
        _viewer: databases_core::models::Viewer,
        _change: databases_core::models::ChangeId,
    ) -> Result<databases_core::journal::UndoOutcome, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }

    async fn table_changes(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
        _table_id: databases_core::models::TableId,
        _since: databases_core::models::TableVersion,
    ) -> Result<databases_core::journal::TableChanges, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }

    async fn row_history(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: databases_core::models::TableId,
        _: databases_core::models::RowId,
    ) -> Result<Vec<databases_core::journal::RowHistoryEntry>, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }

    async fn view_positions(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: databases_core::models::ViewId,
    ) -> Result<Vec<databases_core::models::CardPosition>, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }

    async fn create_database(&self, command: CreateDatabase) -> Result<Database, DatabaseError> {
        self.create_ids.lock().unwrap().push(None);
        Ok(self.create(command))
    }
    async fn list_databases(&self, _: Viewer) -> Result<Vec<ListedDatabase>, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn database_details(&self, _: Viewer) -> Result<Vec<DatabaseDetail>, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn get_database(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<DatabaseDetail, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn rename_database(
        &self,
        _: EntityAccessReceipt<EditAccessLevel>,
        _: String,
    ) -> Result<Database, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn trash_database(
        &self,
        _: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<(), DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn restore_database(
        &self,
        _: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<(), DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn delete_database_permanently(
        &self,
        _: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<(), DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn infer_column_type(
        &self,
        _: EntityAccessReceipt<EditAccessLevel>,
        _: InferColumnType,
    ) -> Result<InferColumnTypeOutcome, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn column_casts(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: TableId,
        _: ColumnId,
    ) -> Result<Vec<ColumnCast>, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn column_conversion(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        table_id: TableId,
        column_id: ColumnId,
        to: ColumnKind,
    ) -> Result<ColumnConversion, DatabaseError> {
        self.conversions
            .lock()
            .unwrap()
            .push((table_id, column_id, to));
        Ok(self
            .conversion
            .lock()
            .unwrap()
            .take()
            .expect("the test sets the conversion it answers"))
    }
    async fn share_awareness(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: Viewer,
        _: Awareness,
    ) -> Result<(), DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn save_query(
        &self,
        _: Viewer,
        _: Option<DatabaseId>,
        _: QueryDefinition,
    ) -> Result<SavedQuery, SavedQueryError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn get_query(&self, _: Viewer, _: QueryId) -> Result<SavedQuery, SavedQueryError> {
        unimplemented!("{ONLY_OPS}")
    }
}

impl DatabaseSharingService for RecordingService {
    async fn share_permissions(
        &self,
        _: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<SharePermissionV2, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
    async fn update_share_permissions(
        &self,
        _: EntityAccessReceipt<OwnerAccessLevel>,
        _: UpdateSharePermissionRequestV2,
    ) -> Result<SharePermissionV2, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
}

impl databases_core::duplicate::DatabaseDuplicateService for RecordingService {
    async fn duplicate_database(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        owner: MacroUserIdStr<'static>,
        acting_bot: Option<BotId>,
        name: Option<String>,
    ) -> Result<Database, DatabaseError> {
        self.duplicates.lock().unwrap().push((
            receipt.entity().entity_id.to_string(),
            owner.to_string(),
            acting_bot,
            name.clone(),
        ));
        Ok(Database {
            id: DatabaseId::from_uuid(Uuid::from_u128(0xc0b1)),
            name: name.unwrap_or_else(|| "Plans copy".into()),
            appearance: None,
            owner_id: owner.to_string(),
            created_at: chrono::DateTime::UNIX_EPOCH,
            trashed_at: None,
            project_id: None,
        })
    }
}

impl DatabaseTransferService for RecordingService {
    async fn import_table(
        &self,
        _: EntityAccessReceipt<EditAccessLevel>,
        _: Viewer,
        _: ImportTable,
    ) -> Result<Table, DatabaseError> {
        unimplemented!("{ONLY_OPS}")
    }
}

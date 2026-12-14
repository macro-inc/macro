//! Toolset tests over a fake service and entity access: receipts gate the
//! schema operations and errors reach the model in a form it can act on.

use std::sync::{Arc, Mutex};

use ai_toolset::schema::generate_validated_input_schema;
use ai_toolset::{AsyncTool, RequestContext, ServiceContext};
use chrono::Utc;
use databases_types::position::Position;
use databases_types::{ColumnId, DatabaseId, TableId, ViewId};
use macro_user_id::lowercased::Lowercase;
use macro_user_id::user_id::MacroUserId;
use properties_types::service::property_definition::PropertyDefinition;
use properties_types::service::property_definition_with_options::PropertyDefinitionWithOptions;
use properties_types::service::property_option::{PropertyOption, PropertyOptionValue};
use properties_types::shared::{DataType, PropertyOwner};
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::BotAccessScope, entity_access_core::models::BotId,
    entity_access_core::models::CallChannelInfo,
    entity_access_core::models::Entity as AccessEntity,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType as AccessEntityType,
    entity_access_core::models::OwnerAccessLevel, entity_access_core::models::RequiredPermission,
    entity_access_core::models::TeamRole, entity_access_core::models::UserTeamInfo,
};

use super::*;
mod receipts;
mod relations;
mod rendering;
mod schemas;
mod views;
use databases_core::models::{Column, ColumnDetail, Database, Table, TableDetail, TableVersion};

const USER: &str = "macro|wolf@macro.com";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(USER).expect("valid user id")
}

fn request_context() -> RequestContext {
    RequestContext::new(user())
}

/// What the fake service was asked to do, so a test can assert a denied call
/// never reached it.
#[derive(Debug, Default, PartialEq)]
struct Calls {
    listed: usize,
    described: usize,
    /// The agent each attributed write reached the service as.
    acting_bots: Vec<Option<BotId>>,
    /// Every batch of ops the service was asked to apply.
    applied: Vec<OpBatch>,
}

#[derive(Clone, Default)]
struct FakeService {
    calls: Arc<Mutex<Calls>>,
    multi_select_group: bool,
    /// The described table's views.
    views: Vec<databases_core::models::DatabaseView>,
}

const DATABASE_ID: DatabaseId =
    DatabaseId::from_uuid(Uuid::from_u128(0x0dbb_0000_0000_0000_0000_0000_0000_0001));
const TABLE_ID: TableId =
    TableId::from_uuid(Uuid::from_u128(0x7ab1_0000_0000_0000_0000_0000_0000_0001));
const COLUMN_ID: ColumnId =
    ColumnId::from_uuid(Uuid::from_u128(0xc01a_0000_0000_0000_0000_0000_0000_0001));
const VIEW_ID: ViewId =
    ViewId::from_uuid(Uuid::from_u128(0x71e0_0000_0000_0000_0000_0000_0000_0001));

fn database() -> Database {
    Database {
        appearance: None,
        id: DATABASE_ID,
        name: "Offsite".to_string(),
        owner_id: USER.to_string(),
        created_at: Utc::now(),
        trashed_at: None,
        project_id: None,
    }
}

fn table() -> Table {
    Table {
        id: TABLE_ID,
        database_id: DATABASE_ID,
        name: "Guests".to_string(),
        position: "80".parse().unwrap(),
        version: TableVersion(3),
    }
}

/// A select column with two options, which is what exercises option rendering.
fn status_column() -> ColumnDetail {
    ColumnDetail {
        column: Column {
            protections: vec![],
            nullable: true,
            infer_type: false,
            display_name: None,
            id: COLUMN_ID,
            table_id: TABLE_ID,
            property_definition_id: Uuid::nil(),
            position: "80".parse().unwrap(),
            config: None,
        },
        sql_name: "\"Status\"".to_string(),
        definition: PropertyDefinitionWithOptions {
            definition: PropertyDefinition {
                id: Uuid::nil(),
                owner: PropertyOwner::Database {
                    database_id: DATABASE_ID.into_uuid(),
                },
                display_name: "Status".to_string(),
                data_type: DataType::SelectString,
                is_multi_select: false,
                specific_entity_type: None,
                created_at: Utc::now(),
                updated_at: Utc::now(),
                is_system: false,
                is_metadata: false,
            },
            property_options: vec![option("Going", 0), option("Declined", 1)],
        },
        writable: true,
        shared_outside_database: false,
        entity_property_status: None,
        entity_property_target_name: None,
    }
}

fn option(label: &str, display_order: i32) -> PropertyOption {
    PropertyOption {
        id: Uuid::new_v4(),
        property_definition_id: Uuid::nil(),
        display_order,
        value: PropertyOptionValue::String(label.to_string()),
        color: None,
        group: None,
        owner: None,
        source_option_id: None,
        archived: false,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

fn detail(grant: AccessLevel) -> DatabaseDetail {
    DatabaseDetail {
        database: database(),
        grant,
        tables: vec![TableDetail {
            table: table(),
            sql_name: "\"Offsite\".\"Guests\"".to_string(),
            columns: vec![status_column()],
            views: vec![],
        }],
    }
}

impl DatabasesService for FakeService {
    async fn set_appearance(
        &self,
        _receipt: EntityAccessReceipt<EditAccessLevel>,
        _appearance: entity_kind::EntityAppearance,
    ) -> Result<entity_kind::EntityAppearance, DatabaseError> {
        Err(DatabaseError::Unauthorized)
    }
    async fn create_database(
        &self,
        _command: databases_core::models::CreateDatabase,
    ) -> Result<Database, DatabaseError> {
        unimplemented!("database creation runs through the SQL tool")
    }

    async fn list_databases(&self, _viewer: Viewer) -> Result<Vec<ListedDatabase>, DatabaseError> {
        self.calls.lock().unwrap().listed += 1;
        Ok(vec![ListedDatabase {
            database: database(),
            grant: AccessLevel::Owner,
            tables: vec![table()],
        }])
    }

    async fn database_details(
        &self,
        _viewer: Viewer,
    ) -> Result<Vec<DatabaseDetail>, DatabaseError> {
        unimplemented!("no tool reads every database in detail")
    }

    async fn share_awareness(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
        _viewer: Viewer,
        _state: databases_core::models::Awareness,
    ) -> Result<(), DatabaseError> {
        unimplemented!("the toolset does not share awareness")
    }

    async fn column_conversion(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
        _table_id: TableId,
        _column_id: ColumnId,
        _to: databases_types::ColumnKind,
    ) -> Result<databases_core::models::ColumnConversion, DatabaseError> {
        unimplemented!("no tool converts a column into a new one")
    }

    async fn apply_ops_with_changes(
        &self,
        _receipt: EntityAccessReceipt<EditAccessLevel>,
        _viewer: databases_core::models::Viewer,
        _batch: databases_core::models::OpBatch,
    ) -> Result<databases_core::models::AppliedOps, DatabaseError> {
        unimplemented!("the toolset does not undo")
    }

    async fn undo_change(
        &self,
        _receipt: EntityAccessReceipt<EditAccessLevel>,
        _viewer: databases_core::models::Viewer,
        _change: databases_core::models::ChangeId,
    ) -> Result<databases_core::journal::UndoOutcome, DatabaseError> {
        unimplemented!("the toolset does not undo")
    }

    async fn table_changes(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
        _table_id: databases_core::models::TableId,
        _since: databases_core::models::TableVersion,
    ) -> Result<databases_core::journal::TableChanges, DatabaseError> {
        unimplemented!("the toolset reads no table changes")
    }

    async fn row_history(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
        _table_id: databases_core::models::TableId,
        _row_id: databases_core::models::RowId,
    ) -> Result<Vec<databases_core::journal::RowHistoryEntry>, DatabaseError> {
        unimplemented!("the toolset reads no history")
    }

    async fn view_positions(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
        _view_id: databases_core::models::ViewId,
    ) -> Result<Vec<databases_core::models::CardPosition>, DatabaseError> {
        unimplemented!("the toolset does not read card places")
    }

    /// Answers each op as the service would, every touched table moving to
    /// version 4; a view op answers the view it would leave, as of a fixed
    /// time.
    async fn apply_ops(
        &self,
        _receipt: EntityAccessReceipt<EditAccessLevel>,
        viewer: Viewer,
        batch: OpBatch,
    ) -> Result<Vec<OpResult>, DatabaseError> {
        use databases_types::{DatabaseOp, ViewChange, ViewResult};
        {
            let mut calls = self.calls.lock().unwrap();
            calls.applied.push(batch.clone());
            calls.acting_bots.push(viewer.acting_bot);
        }
        let at = chrono::DateTime::UNIX_EPOCH;
        let table_version = TableVersion(4);
        Ok(batch
            .ops
            .into_iter()
            .map(|op| match op {
                DatabaseOp::View {
                    table,
                    view: id,
                    change: ViewChange::Create { view },
                } => OpResult::View {
                    table,
                    view: id,
                    table_version,
                    change: ViewResult::Created {
                        view: Box::new(databases_core::models::DatabaseView {
                            id,
                            database_id: DATABASE_ID,
                            table_id: table,
                            name: view.name,
                            position: "80".parse::<Position>().unwrap(),
                            query: view.query,
                            layout: view
                                .layout
                                .with_default_title(Some(COLUMN_ID))
                                .expect("a title to default to"),
                            created_at: at,
                            updated_at: at,
                            display: None,
                        }),
                    },
                },
                DatabaseOp::View {
                    table,
                    view,
                    change:
                        ViewChange::Update {
                            name,
                            query,
                            layout,
                            display,
                        },
                } => {
                    let current = self
                        .views
                        .iter()
                        .find(|stored| stored.id == view)
                        .expect("the view the tool found")
                        .clone();
                    OpResult::View {
                        table,
                        view,
                        table_version,
                        change: ViewResult::Updated {
                            view: Box::new(databases_core::models::DatabaseView {
                                name: name.unwrap_or(current.name),
                                query: query.unwrap_or(current.query),
                                layout: layout
                                    .and_then(|layout| layout.with_default_title(Some(COLUMN_ID)))
                                    .unwrap_or(current.layout),
                                display: display.or(current.display),
                                ..current
                            }),
                        },
                    }
                }
                DatabaseOp::View {
                    table,
                    view,
                    change: ViewChange::Delete,
                } => OpResult::View {
                    table,
                    view,
                    table_version,
                    change: ViewResult::Deleted,
                },
                other => unimplemented!("the toolset sends no {other:?}"),
            })
            .collect())
    }

    /// The fixed database, with the views used by saved-view tests.
    async fn get_database(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<DatabaseDetail, DatabaseError> {
        let mut calls = self.calls.lock().unwrap();
        calls.described += 1;
        let mut database = detail(AccessLevel::Owner);
        let status = &mut database.tables[0].columns[0].definition;
        status.definition.is_multi_select = self.multi_select_group;
        database.tables[0].views = self.views.clone();
        Ok(database)
    }

    async fn rename_database(
        &self,
        _receipt: EntityAccessReceipt<EditAccessLevel>,
        _name: String,
    ) -> Result<Database, DatabaseError> {
        unimplemented!("database renames run through the SQL tool")
    }

    async fn infer_column_type(
        &self,
        _: EntityAccessReceipt<EditAccessLevel>,
        _: databases_core::models::InferColumnType,
    ) -> Result<databases_core::models::InferColumnTypeOutcome, DatabaseError> {
        unimplemented!("tool tests do not infer column types")
    }

    async fn column_casts(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: TableId,
        _: ColumnId,
    ) -> Result<Vec<databases_core::models::ColumnCast>, DatabaseError> {
        unimplemented!("tool tests do not preview type changes")
    }

    async fn trash_database(
        &self,
        _receipt: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<(), DatabaseError> {
        unimplemented!("the toolset does not trash databases")
    }

    async fn restore_database(
        &self,
        _receipt: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<(), DatabaseError> {
        unimplemented!("the toolset does not restore databases")
    }

    async fn delete_database_permanently(
        &self,
        _receipt: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<(), DatabaseError> {
        unimplemented!("the toolset does not delete databases")
    }

    async fn save_query(
        &self,
        _viewer: Viewer,
        _database_id: Option<databases_core::models::DatabaseId>,
        _definition: databases_core::models::QueryDefinition,
    ) -> Result<databases_core::models::SavedQuery, databases_core::models::SavedQueryError> {
        unimplemented!("no tool saves a query")
    }

    async fn get_query(
        &self,
        _viewer: Viewer,
        _id: databases_core::models::QueryId,
    ) -> Result<databases_core::models::SavedQuery, databases_core::models::SavedQueryError> {
        unimplemented!("no tool reads a saved query back")
    }
}

/// Grants exactly `level`, or nothing at all when `level` is `None`.
#[derive(Clone)]
struct FakeAccess {
    level: Option<AccessLevel>,
}

impl FakeAccess {
    fn granting(level: AccessLevel) -> Arc<Self> {
        Arc::new(Self { level: Some(level) })
    }

    fn denying() -> Arc<Self> {
        Arc::new(Self { level: None })
    }
}

impl EntityAccessService for FakeAccess {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: AccessEntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let Some(access_level) = self.level else {
            return Err(AccessError::Unauthorized);
        };
        EntityAccessReceipt::try_new_authenticated_user(
            user(),
            AccessEntity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            EntityPermission::AccessLevel { access_level },
        )
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        bot_id: BotId,
        scope: BotAccessScope,
        entity_id: &str,
        entity_type: AccessEntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let Some(access_level) = self.level else {
            return Err(AccessError::Unauthorized);
        };
        EntityAccessReceipt::try_new_bot(
            bot_id.into_storage_id(),
            (&scope).into(),
            AccessEntity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            EntityPermission::AccessLevel { access_level },
        )
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: AccessEntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        Ok(self.level)
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: AccessEntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        self.level.ok_or(AccessError::Unauthorized)
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: AccessEntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: AccessEntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        self.level
            .map(|access_level| EntityPermission::AccessLevel { access_level })
            .ok_or(AccessError::Unauthorized)
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: AccessEntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        unimplemented!("databases tools never touch CRM entities")
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: AccessEntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Ok(vec![user()])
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

type Context = DatabasesToolContext<FakeService, FakeAccess>;

fn context(access: Arc<FakeAccess>) -> (Context, Arc<Mutex<Calls>>) {
    let service = FakeService::default();
    let calls = service.calls.clone();
    (DatabasesToolContext::new(service, access), calls)
}

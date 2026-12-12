//! The shared fixture: three databases, their tables and the viewers' grants.
use std::sync::{Arc, Mutex};

use chrono::{TimeZone, Utc};
use databases_core::models::{
    Column, ColumnConfig, ColumnDetail, Database, DatabaseDetail, Table, TableDetail, TableVersion,
};
use databases_types::position::Position;
use databases_types::{ColumnId, DatabaseId, OptionId, RowId, TableId};
use entity_access_core::models::AccessLevel;
use properties_types::service::property_definition::PropertyDefinition;
use properties_types::service::property_definition_with_options::PropertyDefinitionWithOptions;
use properties_types::service::property_option::{PropertyOption, PropertyOptionValue};
use properties_types::service::property_value::PropertyValue;
use properties_types::shared::{
    DataType, EntityReference, EntityType as PropertyEntityType, PropertyOwner,
};
use uuid::Uuid;

use super::{OWNER, STRANGER, Shared, StoredRow, VIEWER, World};

pub const OFFSITE: DatabaseId = DatabaseId::from_uuid(Uuid::from_u128(0xdb01));
pub const GUESTS: TableId = TableId::from_uuid(Uuid::from_u128(0x7a01));
pub const VENUES: DatabaseId = DatabaseId::from_uuid(Uuid::from_u128(0xdb02));
pub const HALLS: TableId = TableId::from_uuid(Uuid::from_u128(0x7a02));
pub const SECRET: DatabaseId = DatabaseId::from_uuid(Uuid::from_u128(0xdb03));
pub const PLANS: TableId = TableId::from_uuid(Uuid::from_u128(0x7a03));

pub const NAME: Uuid = Uuid::from_u128(0xc001);
pub const STATUS: Uuid = Uuid::from_u128(0xc002);
pub const HALL: Uuid = Uuid::from_u128(0xc003);
pub const CONTACT: Uuid = Uuid::from_u128(0xc004);
pub const HALL_NAME: Uuid = Uuid::from_u128(0xc005);
pub const PLAN_NAME: Uuid = Uuid::from_u128(0xc006);

pub const NAME_COLUMN: ColumnId = ColumnId::from_uuid(Uuid::from_u128(0xb001));
pub const STATUS_COLUMN: ColumnId = ColumnId::from_uuid(Uuid::from_u128(0xb002));
pub const HALL_COLUMN: ColumnId = ColumnId::from_uuid(Uuid::from_u128(0xb003));
pub const CONTACT_COLUMN: ColumnId = ColumnId::from_uuid(Uuid::from_u128(0xb004));
pub const HALL_NAME_COLUMN: ColumnId = ColumnId::from_uuid(Uuid::from_u128(0xb005));
pub const PLAN_NAME_COLUMN: ColumnId = ColumnId::from_uuid(Uuid::from_u128(0xb006));

pub const GOING: OptionId = OptionId::from_uuid(Uuid::from_u128(0xa001));
pub const MAYBE: OptionId = OptionId::from_uuid(Uuid::from_u128(0xa002));

pub const MARIA: RowId = RowId::from_uuid(Uuid::from_u128(0xe001));
pub const SAM: RowId = RowId::from_uuid(Uuid::from_u128(0xe002));
pub const BALLROOM: RowId = RowId::from_uuid(Uuid::from_u128(0xe003));
pub const LAUNCH: RowId = RowId::from_uuid(Uuid::from_u128(0xe004));

/// `Offsite.Guests` (relating to `Venues.Halls`) and `Venues` are the
/// owner's; the viewer can read `Offsite`; `Secret.Plans` is the
/// stranger's alone.
pub fn world() -> Shared {
    let reference = |id: &str| {
        PropertyValue::EntityRef(vec![EntityReference {
            entity_id: id.to_string(),
            entity_type: PropertyEntityType::User,
            specific_message_id: None,
        }])
    };
    Arc::new(Mutex::new(World {
        databases: vec![
            DatabaseDetail {
                database: Database {
                    id: OFFSITE,
                    name: "Offsite".into(),
                    owner_id: OWNER.to_string(),
                    created_at: Utc::now(),
                    trashed_at: None,
                    appearance: None,
                    project_id: None,
                },
                grant: AccessLevel::Owner,
                tables: vec![TableDetail {
                    table: Table {
                        id: GUESTS,
                        database_id: OFFSITE,
                        name: "Guests".into(),
                        position: "80".parse::<Position>().unwrap(),
                        version: TableVersion(1),
                    },
                    sql_name: "\"Guests\"".into(),
                    columns: vec![
                        ColumnDetail {
                            column: Column {
                                protections: vec![],
                                nullable: true,
                                id: NAME_COLUMN,
                                table_id: GUESTS,
                                property_definition_id: NAME,
                                position: "80".parse::<Position>().unwrap(),
                                config: None,
                                display_name: None,
                                infer_type: false,
                            },
                            sql_name: "\"Name\"".into(),
                            definition: PropertyDefinitionWithOptions {
                                definition: PropertyDefinition {
                                    id: NAME,
                                    owner: PropertyOwner::System,
                                    display_name: "Name".into(),
                                    data_type: DataType::String,
                                    is_multi_select: false,
                                    specific_entity_type: None,
                                    created_at: Utc::now(),
                                    updated_at: Utc::now(),
                                    is_system: false,
                                    is_metadata: false,
                                },
                                property_options: Vec::new(),
                            },
                            writable: true,
                            shared_outside_database: true,
                            entity_property_status: None,
                            entity_property_target_name: None,
                        },
                        ColumnDetail {
                            column: Column {
                                protections: vec![],
                                nullable: true,
                                id: STATUS_COLUMN,
                                table_id: GUESTS,
                                property_definition_id: STATUS,
                                position: "8180".parse::<Position>().unwrap(),
                                config: None,
                                display_name: None,
                                infer_type: false,
                            },
                            sql_name: "\"Status\"".into(),
                            definition: PropertyDefinitionWithOptions {
                                definition: PropertyDefinition {
                                    id: STATUS,
                                    owner: PropertyOwner::System,
                                    display_name: "Status".into(),
                                    data_type: DataType::SelectString,
                                    is_multi_select: false,
                                    specific_entity_type: None,
                                    created_at: Utc::now(),
                                    updated_at: Utc::now(),
                                    is_system: false,
                                    is_metadata: false,
                                },
                                property_options: vec![
                                    PropertyOption {
                                        id: GOING.into_uuid(),
                                        property_definition_id: STATUS,
                                        display_order: 0,
                                        value: PropertyOptionValue::String("Going".into()),
                                        color: None,
                                        group: None,
                                        owner: None,
                                        source_option_id: None,
                                        archived: false,
                                        created_at: Utc::now(),
                                        updated_at: Utc::now(),
                                    },
                                    PropertyOption {
                                        id: MAYBE.into_uuid(),
                                        property_definition_id: STATUS,
                                        display_order: 1,
                                        value: PropertyOptionValue::String("Maybe".into()),
                                        color: None,
                                        group: None,
                                        owner: None,
                                        source_option_id: None,
                                        archived: false,
                                        created_at: Utc::now(),
                                        updated_at: Utc::now(),
                                    },
                                ],
                            },
                            writable: true,
                            shared_outside_database: true,
                            entity_property_status: None,
                            entity_property_target_name: None,
                        },
                        ColumnDetail {
                            column: Column {
                                protections: vec![],
                                nullable: true,
                                id: HALL_COLUMN,
                                table_id: GUESTS,
                                property_definition_id: HALL,
                                position: "8280".parse::<Position>().unwrap(),
                                config: Some(ColumnConfig::Link {
                                    database_id: VENUES,
                                    table_id: HALLS,
                                }),
                                display_name: None,
                                infer_type: false,
                            },
                            sql_name: "\"Hall\"".into(),
                            definition: PropertyDefinitionWithOptions {
                                definition: PropertyDefinition {
                                    id: HALL,
                                    owner: PropertyOwner::System,
                                    display_name: "Hall".into(),
                                    data_type: DataType::Entity,
                                    is_multi_select: true,
                                    specific_entity_type: None,
                                    created_at: Utc::now(),
                                    updated_at: Utc::now(),
                                    is_system: false,
                                    is_metadata: false,
                                },
                                property_options: Vec::new(),
                            },
                            writable: true,
                            shared_outside_database: true,
                            entity_property_status: None,
                            entity_property_target_name: None,
                        },
                        ColumnDetail {
                            column: Column {
                                protections: vec![],
                                nullable: true,
                                id: CONTACT_COLUMN,
                                table_id: GUESTS,
                                property_definition_id: CONTACT,
                                position: "8380".parse::<Position>().unwrap(),
                                config: None,
                                display_name: None,
                                infer_type: false,
                            },
                            sql_name: "\"Contact\"".into(),
                            definition: PropertyDefinitionWithOptions {
                                definition: PropertyDefinition {
                                    id: CONTACT,
                                    owner: PropertyOwner::System,
                                    display_name: "Contact".into(),
                                    data_type: DataType::Entity,
                                    is_multi_select: false,
                                    specific_entity_type: Some(properties_types::EntityType::User),
                                    created_at: Utc::now(),
                                    updated_at: Utc::now(),
                                    is_system: false,
                                    is_metadata: false,
                                },
                                property_options: Vec::new(),
                            },
                            writable: true,
                            shared_outside_database: true,
                            entity_property_status: None,
                            entity_property_target_name: None,
                        },
                    ],
                    views: Vec::new(),
                }],
            },
            DatabaseDetail {
                database: Database {
                    id: VENUES,
                    name: "Venues".into(),
                    owner_id: OWNER.to_string(),
                    created_at: Utc::now(),
                    trashed_at: None,
                    appearance: None,
                    project_id: None,
                },
                grant: AccessLevel::Owner,
                tables: vec![TableDetail {
                    table: Table {
                        id: HALLS,
                        database_id: VENUES,
                        name: "Halls".into(),
                        position: "80".parse::<Position>().unwrap(),
                        version: TableVersion(1),
                    },
                    sql_name: "\"Halls\"".into(),
                    columns: vec![ColumnDetail {
                        column: Column {
                            protections: vec![],
                            nullable: true,
                            id: HALL_NAME_COLUMN,
                            table_id: HALLS,
                            property_definition_id: HALL_NAME,
                            position: "80".parse::<Position>().unwrap(),
                            config: None,
                            display_name: None,
                            infer_type: false,
                        },
                        sql_name: "\"Name\"".into(),
                        definition: PropertyDefinitionWithOptions {
                            definition: PropertyDefinition {
                                id: HALL_NAME,
                                owner: PropertyOwner::System,
                                display_name: "Name".into(),
                                data_type: DataType::String,
                                is_multi_select: false,
                                specific_entity_type: None,
                                created_at: Utc::now(),
                                updated_at: Utc::now(),
                                is_system: false,
                                is_metadata: false,
                            },
                            property_options: Vec::new(),
                        },
                        writable: true,
                        shared_outside_database: true,
                        entity_property_status: None,
                        entity_property_target_name: None,
                    }],
                    views: Vec::new(),
                }],
            },
            DatabaseDetail {
                database: Database {
                    id: SECRET,
                    name: "Secret".into(),
                    owner_id: OWNER.to_string(),
                    created_at: Utc::now(),
                    trashed_at: None,
                    appearance: None,
                    project_id: None,
                },
                grant: AccessLevel::Owner,
                tables: vec![TableDetail {
                    table: Table {
                        id: PLANS,
                        database_id: SECRET,
                        name: "Plans".into(),
                        position: "80".parse::<Position>().unwrap(),
                        version: TableVersion(1),
                    },
                    sql_name: "\"Plans\"".into(),
                    columns: vec![ColumnDetail {
                        column: Column {
                            protections: vec![],
                            nullable: true,
                            id: PLAN_NAME_COLUMN,
                            table_id: PLANS,
                            property_definition_id: PLAN_NAME,
                            position: "80".parse::<Position>().unwrap(),
                            config: None,
                            display_name: None,
                            infer_type: false,
                        },
                        sql_name: "\"Name\"".into(),
                        definition: PropertyDefinitionWithOptions {
                            definition: PropertyDefinition {
                                id: PLAN_NAME,
                                owner: PropertyOwner::System,
                                display_name: "Name".into(),
                                data_type: DataType::String,
                                is_multi_select: false,
                                specific_entity_type: None,
                                created_at: Utc::now(),
                                updated_at: Utc::now(),
                                is_system: false,
                                is_metadata: false,
                            },
                            property_options: Vec::new(),
                        },
                        writable: true,
                        shared_outside_database: true,
                        entity_property_status: None,
                        entity_property_target_name: None,
                    }],
                    views: Vec::new(),
                }],
            },
        ],
        grants: vec![
            (OWNER, OFFSITE, AccessLevel::Owner),
            (OWNER, VENUES, AccessLevel::Owner),
            (VIEWER, OFFSITE, AccessLevel::View),
            (STRANGER, SECRET, AccessLevel::Owner),
        ],
        rows: vec![
            StoredRow {
                id: MARIA.into_uuid(),
                table_id: GUESTS,
                database_id: OFFSITE,
                position: "80".to_string(),
                created_at: Utc.with_ymd_and_hms(2026, 9, 1, 9, 1, 0).unwrap(),
                cells: vec![
                    (NAME, PropertyValue::Str("Maria".into())),
                    (STATUS, PropertyValue::SelectOption(vec![GOING.into_uuid()])),
                    (
                        HALL,
                        PropertyValue::EntityRef(vec![EntityReference {
                            entity_id: BALLROOM.to_string(),
                            entity_type: PropertyEntityType::DatabaseRow,
                            specific_message_id: None,
                        }]),
                    ),
                    (CONTACT, reference("macro|maria@macro.com")),
                ],
            },
            StoredRow {
                id: SAM.into_uuid(),
                table_id: GUESTS,
                database_id: OFFSITE,
                position: "8180".to_string(),
                created_at: Utc.with_ymd_and_hms(2026, 9, 1, 9, 2, 0).unwrap(),
                cells: vec![
                    (NAME, PropertyValue::Str("Sam".into())),
                    (STATUS, PropertyValue::SelectOption(vec![MAYBE.into_uuid()])),
                ],
            },
            StoredRow {
                id: BALLROOM.into_uuid(),
                table_id: HALLS,
                database_id: VENUES,
                position: "8280".to_string(),
                created_at: Utc.with_ymd_and_hms(2026, 9, 1, 9, 3, 0).unwrap(),
                cells: vec![(HALL_NAME, PropertyValue::Str("Ballroom".into()))],
            },
            StoredRow {
                id: LAUNCH.into_uuid(),
                table_id: PLANS,
                database_id: SECRET,
                position: "8380".to_string(),
                created_at: Utc.with_ymd_and_hms(2026, 9, 1, 9, 4, 0).unwrap(),
                cells: vec![(PLAN_NAME, PropertyValue::Str("Launch".into()))],
            },
        ],
        contacts: vec!["macro|maria@macro.com", "macro|sam@macro.com"],
        ..World::default()
    }))
}

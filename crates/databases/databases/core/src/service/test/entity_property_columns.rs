//! Entity-property columns: live-synced projections of properties from
//! referenced entities, with `#13983` visibility enforcement, formula/write/
//! delete/retype/board guards, duplicate remapping, and journal undo.

use databases_types::views::{NewView, RequestedLayout, ViewQuery};
use databases_types::{EntityKind, EntityPropertyTarget, EntityRef, Formula, Operator};

use super::*;
use crate::duplicate::DatabaseDuplicateService;
use crate::journal::UndoOutcome;
use crate::models::{CastVerdict, ColumnConfig, EntityPropertyTargetStatus};

fn view(database_id: DatabaseId) -> EntityAccessReceipt<ViewAccessLevel> {
    receipt::<ViewAccessLevel>(database_id, OWNER, AccessLevel::Owner)
}

#[tokio::test]
async fn entity_property_columns_hydrate_two_sources_live_and_redact_restricted_or_deleted() {
    let seeded = seeded().await;
    let (world, svc, db, table_id) = (
        seeded.world,
        seeded.service,
        seeded.database_id,
        seeded.table_id,
    );

    let team_id = Uuid::new_v4();
    let mut role_def = definition(
        "Role",
        DataType::SelectString,
        false,
        PropertyOwner::Team { team_id },
    );
    let opt_pm_id = Uuid::new_v4();
    role_def.property_options.push(PropertyOption {
        id: opt_pm_id,
        property_definition_id: role_def.definition.id,
        display_order: 0,
        value: PropertyOptionValue::String("PM".into()),
        color: Some("#2563EB".into()),
        group: None,
        owner: None,
        source_option_id: None,
        archived: false,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    });
    let role_id = role_def.definition.id;

    let private_def = definition(
        "Private Score",
        DataType::Number,
        false,
        PropertyOwner::User {
            user_id: OWNER.to_string(),
        },
    );
    let private_id = private_def.definition.id;

    {
        let mut w = world.lock().unwrap();
        w.definitions.insert(role_id, role_def);
        w.definitions.insert(private_id, private_def);
        w.editable_definitions
            .insert(OWNER.to_string(), vec![role_id, private_id]);
        w.grants
            .entry(VIEWER.to_string())
            .or_default()
            .push((db, AccessLevel::View));
    }

    let spec_doc = ColumnId::generate();
    let review_doc = ColumnId::generate();
    let spec_role = ColumnId::generate();
    let review_role = ColumnId::generate();
    let spec_private = ColumnId::generate();

    let results = svc
        .apply_ops(
            edit(db),
            viewer(OWNER),
            OpBatch {
                ops: vec![
                    DatabaseOp::Column {
                        table: table_id,
                        column: spec_doc,
                        change: ColumnChange::Create {
                            definition: NewColumn::New {
                                name: "Spec Doc".into(),
                                kind: ColumnKind::Entity {
                                    target: EntityKind::Document,
                                    multi: false,
                                },
                                options: Vec::new(),
                                infer_type: false,
                            },
                            after: None,
                        },
                    },
                    DatabaseOp::Column {
                        table: table_id,
                        column: review_doc,
                        change: ColumnChange::Create {
                            definition: NewColumn::New {
                                name: "Review Doc".into(),
                                kind: ColumnKind::Entity {
                                    target: EntityKind::Document,
                                    multi: false,
                                },
                                options: Vec::new(),
                                infer_type: false,
                            },
                            after: None,
                        },
                    },
                    DatabaseOp::Column {
                        table: table_id,
                        column: spec_role,
                        change: ColumnChange::Create {
                            definition: NewColumn::EntityProperty {
                                name: "Spec Role".into(),
                                source_column: spec_doc,
                                target: EntityPropertyTarget::Property {
                                    property_id: PropertyId::from_uuid(role_id),
                                },
                            },
                            after: None,
                        },
                    },
                    DatabaseOp::Column {
                        table: table_id,
                        column: review_role,
                        change: ColumnChange::Create {
                            definition: NewColumn::EntityProperty {
                                name: "Review Role".into(),
                                source_column: review_doc,
                                target: EntityPropertyTarget::Property {
                                    property_id: PropertyId::from_uuid(role_id),
                                },
                            },
                            after: None,
                        },
                    },
                    DatabaseOp::Column {
                        table: table_id,
                        column: spec_private,
                        change: ColumnChange::Create {
                            definition: NewColumn::EntityProperty {
                                name: "Spec Private".into(),
                                source_column: spec_doc,
                                target: EntityPropertyTarget::Property {
                                    property_id: PropertyId::from_uuid(private_id),
                                },
                            },
                            after: None,
                        },
                    },
                ],
                base_versions: HashMap::new(),
            },
        )
        .await
        .unwrap();
    assert_eq!(results.len(), 5);

    // Owner sees live hydrated schema with distinct placeholder IDs for both Role projections.
    let owner_detail = svc.get_database(view(db)).await.unwrap();
    let cols = &owner_detail.tables[0].columns;
    let sr = cols.iter().find(|c| c.column.id == spec_role).unwrap();
    let rr = cols.iter().find(|c| c.column.id == review_role).unwrap();
    let sp = cols.iter().find(|c| c.column.id == spec_private).unwrap();

    assert_ne!(
        sr.column.property_definition_id,
        rr.column.property_definition_id
    );
    assert_ne!(sr.column.property_definition_id, role_id);
    assert_eq!(
        sr.definition.definition.id,
        sr.column.property_definition_id
    );
    assert_eq!(sr.definition.definition.data_type, DataType::SelectString);
    assert_eq!(sr.definition.property_options.len(), 1);
    assert_eq!(sr.definition.property_options[0].id, opt_pm_id);
    assert_eq!(
        sr.entity_property_status,
        Some(EntityPropertyTargetStatus::Available)
    );
    assert!(!sr.writable);
    assert!(!sr.shared_outside_database);
    assert_eq!(
        sr.column.config,
        Some(ColumnConfig::EntityProperty {
            source_column_id: spec_doc,
            target: EntityPropertyTarget::Property {
                property_id: PropertyId::from_uuid(role_id),
            },
        })
    );
    assert_eq!(rr.definition.definition.data_type, DataType::SelectString);
    assert_eq!(sp.definition.definition.data_type, DataType::Number);

    // Live sync: adding an option to Role reflects immediately on read.
    let opt_eng_id = Uuid::new_v4();
    world
        .lock()
        .unwrap()
        .definitions
        .get_mut(&role_id)
        .unwrap()
        .property_options
        .push(PropertyOption {
            id: opt_eng_id,
            property_definition_id: role_id,
            display_order: 1,
            value: PropertyOptionValue::String("Eng".into()),
            color: Some("#16A34A".into()),
            group: None,
            owner: None,
            source_option_id: None,
            archived: false,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        });
    let updated_detail = svc.get_database(view(db)).await.unwrap();
    let updated_sr = updated_detail.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == spec_role)
        .unwrap();
    assert_eq!(updated_sr.definition.property_options.len(), 2);

    // #13983 redaction: VIEWER has database access but NOT team/private definition access.
    let viewer_receipt = receipt::<ViewAccessLevel>(db, VIEWER, AccessLevel::View);
    let viewer_detail = svc.get_database(viewer_receipt).await.unwrap();
    let v_sr = viewer_detail.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == spec_role)
        .unwrap();
    let v_sp = viewer_detail.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == spec_private)
        .unwrap();
    for restricted in [v_sr, v_sp] {
        assert_eq!(
            restricted.entity_property_status,
            Some(EntityPropertyTargetStatus::Restricted)
        );
        assert_eq!(restricted.definition.definition.data_type, DataType::String);
        assert!(!restricted.definition.definition.is_multi_select);
        assert!(restricted.definition.property_options.is_empty());
    }

    // Deleted target degrades cleanly to Deleted without breaking table reads.
    world.lock().unwrap().definitions.remove(&role_id);
    let after_delete = svc.get_database(view(db)).await.unwrap();
    let d_sr = after_delete.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == spec_role)
        .unwrap();
    assert_eq!(
        d_sr.entity_property_status,
        Some(EntityPropertyTargetStatus::Deleted)
    );
    assert_eq!(d_sr.definition.definition.data_type, DataType::String);
    assert!(d_sr.definition.property_options.is_empty());
}

#[tokio::test]
async fn entity_property_guards_block_invalid_configs_formulas_writes_deletes_retypes_and_boards() {
    let seeded = seeded().await;
    let (world, svc, db, table_id, row_id) = (
        seeded.world,
        seeded.service,
        seeded.database_id,
        seeded.table_id,
        seeded.row_id,
    );

    let team_id = Uuid::new_v4();
    let doc_num = definition(
        "Doc Score",
        DataType::Number,
        false,
        PropertyOwner::Team { team_id },
    );
    let doc_num_id = doc_num.definition.id;

    let mut task_only = definition(
        "Parent Task",
        DataType::Entity,
        false,
        PropertyOwner::System,
    );
    // SystemPropertyKey::PARENT_TASK_UUID
    task_only.definition.id = Uuid::from_u128(0x00000001_0000_0000_0000_000000000005);
    task_only.definition.is_system = true;
    task_only.definition.specific_entity_type = Some(PropertyEntityType::Task);
    let task_only_id = task_only.definition.id;

    let company_deal = definition(
        "Deal Stage",
        DataType::SelectString,
        false,
        PropertyOwner::Team { team_id },
    );
    let company_deal_id = company_deal.definition.id;

    let foreign_private = definition(
        "Stranger Note",
        DataType::String,
        false,
        PropertyOwner::User {
            user_id: STRANGER.to_string(),
        },
    );
    let foreign_private_id = foreign_private.definition.id;

    let db_owned_id = seeded.name_column.property_definition_id;
    {
        let mut w = world.lock().unwrap();
        w.definitions.insert(doc_num_id, doc_num);
        w.definitions.insert(task_only_id, task_only);
        w.definitions.insert(company_deal_id, company_deal);
        w.definitions.insert(foreign_private_id, foreign_private);
        w.editable_definitions
            .insert(OWNER.to_string(), vec![doc_num_id, company_deal_id]);
    }

    let doc_col = ColumnId::generate();
    let multi_doc_col = ColumnId::generate();
    let user_col = ColumnId::generate();
    let company_col = ColumnId::generate();
    let ep_col = ColumnId::generate();

    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![
                DatabaseOp::Column {
                    table: table_id,
                    column: doc_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Doc".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::Document,
                                multi: false,
                            },
                            options: Vec::new(),
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: multi_doc_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Docs".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::Document,
                                multi: true,
                            },
                            options: Vec::new(),
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: user_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Person".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::User,
                                multi: false,
                            },
                            options: Vec::new(),
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: company_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Company".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::Company,
                                multi: false,
                            },
                            options: Vec::new(),
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: ep_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::EntityProperty {
                            name: "Doc Score".into(),
                            source_column: doc_col,
                            target: EntityPropertyTarget::Property {
                                property_id: PropertyId::from_uuid(doc_num_id),
                            },
                        },
                        after: None,
                    },
                },
            ],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();

    // Invalid creation cases: multi-entity, non-entity, unsupported User, chaining,
    // db-owned target, inaccessible target, inapplicable task-only on Doc, company deal field, duplicate.
    let bad_creates = vec![
        (multi_doc_col, doc_num_id, "multi-entity source"),
        (seeded.name_column.id, doc_num_id, "non-entity source"),
        (user_col, doc_num_id, "unsupported entity kind"),
        (ep_col, doc_num_id, "chaining entity property"),
        (doc_col, db_owned_id, "database-owned target"),
        (doc_col, foreign_private_id, "inaccessible target"),
        (doc_col, task_only_id, "task-only property on Document"),
        (company_col, company_deal_id, "company deal property"),
        (doc_col, doc_num_id, "duplicate projection"),
    ];
    for (src, target_id, label) in bad_creates {
        let err = svc
            .apply_ops(
                edit(db),
                viewer(OWNER),
                OpBatch {
                    ops: vec![DatabaseOp::Column {
                        table: table_id,
                        column: ColumnId::generate(),
                        change: ColumnChange::Create {
                            definition: NewColumn::EntityProperty {
                                name: format!("Bad {label}"),
                                source_column: src,
                                target: EntityPropertyTarget::Property {
                                    property_id: PropertyId::from_uuid(target_id),
                                },
                            },
                            after: None,
                        },
                    }],
                    base_versions: HashMap::new(),
                },
            )
            .await;
        assert!(
            matches!(err, Err(DatabaseError::InvalidOp(_))),
            "expected refusal for {label}, got {err:?}"
        );
    }

    // Deleting/retyping source column, mutating/writing EntityProperty column,
    // referencing EntityProperty in a Formula, and grouping a Board by it are all blocked.
    for (op, label) in [
        (
            DatabaseOp::Column {
                table: table_id,
                column: doc_col,
                change: ColumnChange::Delete,
            },
            "delete source column",
        ),
        (
            DatabaseOp::Column {
                table: table_id,
                column: doc_col,
                change: ColumnChange::ChangeType {
                    to: ColumnKind::Text,
                },
            },
            "retype source column",
        ),
        (
            DatabaseOp::Column {
                table: table_id,
                column: ep_col,
                change: ColumnChange::ChangeType {
                    to: ColumnKind::Text,
                },
            },
            "retype entity property column",
        ),
        (
            DatabaseOp::Column {
                table: table_id,
                column: ep_col,
                change: ColumnChange::AddOptions {
                    options: vec![NewOption {
                        id: OptionId::generate(),
                        label: "X".into(),
                    }],
                },
            },
            "add options on entity property column",
        ),
        (
            DatabaseOp::Rows {
                table: table_id,
                change: RowsChange::Update {
                    changes: RowChanges::Uniform {
                        rows: vec![row_id],
                        cells: vec![CellWrite {
                            column: ep_col,
                            value: CellValue::Number(42.0),
                        }],
                    },
                },
            },
            "write cell to entity property column",
        ),
        (
            DatabaseOp::Column {
                table: table_id,
                column: ColumnId::generate(),
                change: ColumnChange::Create {
                    definition: NewColumn::Derived {
                        name: "Leaked Formula".into(),
                        formula: Formula::Binary {
                            operator: Operator::Multiply,
                            left: Box::new(Formula::Column { column: ep_col }),
                            right: Box::new(Formula::Number { value: 2.0 }),
                        },
                    },
                    after: None,
                },
            },
            "formula referencing entity property column",
        ),
        (
            DatabaseOp::View {
                table: table_id,
                view: ViewId::generate(),
                change: ViewChange::Create {
                    view: NewView {
                        name: "Bad Board".into(),
                        layout: RequestedLayout::Board {
                            group_by: ep_col,
                            title: None,
                            lanes: Vec::new(),
                            card_fields: Vec::new(),
                            hide_empty_lanes: false,
                        },
                        query: ViewQuery::default(),
                        display: None,
                    },
                },
            },
            "board grouped by entity property column",
        ),
    ] {
        let err = svc
            .apply_ops(
                edit(db),
                viewer(OWNER),
                OpBatch {
                    ops: vec![op],
                    base_versions: HashMap::new(),
                },
            )
            .await;
        assert!(
            matches!(err, Err(DatabaseError::InvalidOp(_))),
            "expected refusal for {label}, got {err:?}"
        );
    }

    // Casts preview refuses both the EntityProperty column and its referenced source column.
    let casts_src = svc.column_casts(view(db), table_id, doc_col).await.unwrap();
    assert!(casts_src.iter().all(|c| c.cast == CastVerdict::Never));
    let casts_ep = svc.column_casts(view(db), table_id, ep_col).await.unwrap();
    assert!(casts_ep.iter().all(|c| c.cast == CastVerdict::Never));
}

#[tokio::test]
async fn entity_property_retarget_duplicate_and_undo_preserve_wiring() {
    let seeded = seeded().await;
    let (world, svc, db, table_id) = (
        seeded.world,
        seeded.service,
        seeded.database_id,
        seeded.table_id,
    );

    let team_id = Uuid::new_v4();
    let prop_a = definition(
        "Prop A",
        DataType::String,
        false,
        PropertyOwner::Team { team_id },
    );
    let prop_a_id = prop_a.definition.id;

    let prop_b = definition(
        "Prop B",
        DataType::Number,
        false,
        PropertyOwner::Team { team_id },
    );
    let prop_b_id = prop_b.definition.id;

    {
        let mut w = world.lock().unwrap();
        w.definitions.insert(prop_a_id, prop_a);
        w.definitions.insert(prop_b_id, prop_b);
        w.editable_definitions
            .insert(OWNER.to_string(), vec![prop_a_id, prop_b_id]);
    }

    let doc_col = ColumnId::generate();
    let ep_col = ColumnId::generate();
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![
                DatabaseOp::Column {
                    table: table_id,
                    column: doc_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Doc".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::Document,
                                multi: false,
                            },
                            options: Vec::new(),
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: ep_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::EntityProperty {
                            name: "Doc Prop".into(),
                            source_column: doc_col,
                            target: EntityPropertyTarget::Property {
                                property_id: PropertyId::from_uuid(prop_a_id),
                            },
                        },
                        after: None,
                    },
                },
            ],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();

    // Retarget to prop_b and verify journal undo restores prop_a.
    let retarget = svc
        .apply_ops(
            edit(db),
            viewer(OWNER),
            OpBatch {
                ops: vec![DatabaseOp::Column {
                    table: table_id,
                    column: ep_col,
                    change: ColumnChange::SetEntityProperty {
                        source_column: doc_col,
                        target: EntityPropertyTarget::Property {
                            property_id: PropertyId::from_uuid(prop_b_id),
                        },
                    },
                }],
                base_versions: HashMap::new(),
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        retarget.as_slice(),
        [OpResult::Column {
            change: ColumnResult::EntityPropertySet,
            ..
        }]
    ));
    let retarget_change = world.lock().unwrap().journal.last().unwrap().id;
    let detail_b = svc.get_database(view(db)).await.unwrap();
    let ep_b = detail_b.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == ep_col)
        .unwrap();
    assert_eq!(ep_b.definition.definition.data_type, DataType::Number);

    let undo = svc
        .undo_change(edit(db), viewer(OWNER), retarget_change)
        .await
        .unwrap();
    assert!(matches!(undo, UndoOutcome::Reverted { .. }), "{undo:?}");
    let detail_a = svc.get_database(view(db)).await.unwrap();
    let ep_a = detail_a.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == ep_col)
        .unwrap();
    assert_eq!(ep_a.definition.definition.data_type, DataType::String);

    // Duplicate database remaps source_column_id to the copied source column while keeping target property_id.
    let copy_db = svc
        .duplicate_database(view(db), user(OWNER), None, Some("Copy".into()))
        .await
        .unwrap();
    let copy_detail = svc.get_database(view(copy_db.id)).await.unwrap();
    let copy_cols = &copy_detail.tables[0].columns;
    let copy_doc = copy_cols.iter().find(|c| c.name() == "Doc").unwrap();
    let copy_ep = copy_cols.iter().find(|c| c.name() == "Doc Prop").unwrap();
    assert_ne!(copy_doc.column.id, doc_col);
    assert_ne!(copy_ep.column.id, ep_col);
    assert_eq!(
        copy_ep.column.config,
        Some(ColumnConfig::EntityProperty {
            source_column_id: copy_doc.column.id,
            target: EntityPropertyTarget::Property {
                property_id: PropertyId::from_uuid(prop_a_id),
            },
        })
    );

    // Delete & undo delete restores the EntityProperty column and its config.
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![DatabaseOp::Column {
                table: table_id,
                column: ep_col,
                change: ColumnChange::Delete,
            }],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();
    let delete_change = world.lock().unwrap().journal.last().unwrap().id;
    let undo_del = svc
        .undo_change(edit(db), viewer(OWNER), delete_change)
        .await
        .unwrap();
    assert!(
        matches!(undo_del, UndoOutcome::Reverted { .. }),
        "{undo_del:?}"
    );
    let restored = svc.get_database(view(db)).await.unwrap();
    let restored_ep = restored.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == ep_col)
        .unwrap();
    assert_eq!(
        restored_ep.column.config,
        Some(ColumnConfig::EntityProperty {
            source_column_id: doc_col,
            target: EntityPropertyTarget::Property {
                property_id: PropertyId::from_uuid(prop_a_id),
            },
        })
    );
}

#[derive(Debug)]
struct FakeStorageHydrator {
    /// `(viewer_user_id, row_id, placeholder_def_id) -> PropertyValue`
    values: HashMap<(String, RowId, Uuid), PropertyValue>,
}

impl crate::entity_property_hydration::EntityPropertyCellHydrator for FakeStorageHydrator {
    fn hydrate_storage_cells<'a>(
        &'a self,
        user_id: &'a macro_user_id::user_id::MacroUserIdStr<'static>,
        rows: &'a mut HashMap<RowId, HashMap<PropertyDefinitionId, PropertyValue>>,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<(), rootcause::Report>> + Send + 'a>,
    > {
        Box::pin(async move {
            for (&(ref viewer_id, row_id, placeholder_def_id), value) in &self.values {
                if viewer_id == user_id.as_ref()
                    && let Some(row_cells) = rows.get_mut(&row_id)
                {
                    row_cells
                        .entry(placeholder_def_id)
                        .or_insert_with(|| value.clone());
                }
            }
            Ok(())
        })
    }
}

#[tokio::test]
async fn storage_consumers_authorize_and_hydrate_entity_property_columns() {
    use crate::storage::{
        DatabaseStorageService, NoStorageProjection, StorageRowsQuery, StorageRowsRead,
    };
    use databases_types::views::{
        Conjunction, FilterCondition, FilterGroup, FilterNode, FilterTest, SetOperator,
        SortDirection, SortKey, ViewQuery,
    };

    let seeded = seeded().await;
    let (world, svc, db, table_id) = (
        seeded.world,
        seeded.service,
        seeded.database_id,
        seeded.table_id,
    );

    let team_id = Uuid::new_v4();
    let mut tier_def = definition(
        "Tier",
        DataType::SelectString,
        false,
        PropertyOwner::Team { team_id },
    );
    let opt_enterprise_id = Uuid::new_v4();
    let opt_starter_id = Uuid::new_v4();
    tier_def.property_options.push(PropertyOption {
        id: opt_enterprise_id,
        property_definition_id: tier_def.definition.id,
        display_order: 0,
        value: PropertyOptionValue::String("Enterprise".into()),
        color: Some("#2563EB".into()),
        group: None,
        owner: None,
        source_option_id: None,
        archived: false,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    });
    tier_def.property_options.push(PropertyOption {
        id: opt_starter_id,
        property_definition_id: tier_def.definition.id,
        display_order: 1,
        value: PropertyOptionValue::String("Starter".into()),
        color: Some("#16A34A".into()),
        group: None,
        owner: None,
        source_option_id: None,
        archived: false,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    });
    let tier_id = tier_def.definition.id;

    let private_def = definition(
        "Private Score",
        DataType::Number,
        false,
        PropertyOwner::User {
            user_id: OWNER.to_string(),
        },
    );
    let private_id = private_def.definition.id;

    {
        let mut w = world.lock().unwrap();
        w.definitions.insert(tier_id, tier_def);
        w.definitions.insert(private_id, private_def);
        w.editable_definitions
            .insert(OWNER.to_string(), vec![tier_id, private_id]);
        w.editable_definitions
            .insert(VIEWER.to_string(), vec![tier_id]);
    }

    let company_col = ColumnId::generate();
    let tier_col = ColumnId::generate();
    let private_col = ColumnId::generate();
    let row_alpha = RowId::generate();
    let row_beta = RowId::generate();
    let company_a = Uuid::new_v4();
    let company_b = Uuid::new_v4();

    // 1. Storage consumer (e.g. CRM pipeline) can create a Company source column and
    //    live EntityProperty columns through apply_storage_ops.
    svc.apply_storage_ops(
        db,
        viewer(OWNER),
        OpBatch {
            ops: vec![
                DatabaseOp::Column {
                    table: table_id,
                    column: company_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Company".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::Company,
                                multi: false,
                            },
                            options: Vec::new(),
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: tier_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::EntityProperty {
                            name: "Company Tier".into(),
                            source_column: company_col,
                            target: EntityPropertyTarget::Property {
                                property_id: PropertyId::from_uuid(tier_id),
                            },
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: private_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::EntityProperty {
                            name: "Company Score".into(),
                            source_column: company_col,
                            target: EntityPropertyTarget::Property {
                                property_id: PropertyId::from_uuid(private_id),
                            },
                        },
                        after: None,
                    },
                },
                DatabaseOp::Rows {
                    table: table_id,
                    change: RowsChange::Insert {
                        rows: vec![
                            vec![CellWrite {
                                column: company_col,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::Company,
                                    entity_id: company_a.to_string(),
                                }]),
                            }],
                            vec![CellWrite {
                                column: company_col,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::Company,
                                    entity_id: company_b.to_string(),
                                }]),
                            }],
                        ],
                        ids: Some(vec![row_alpha, row_beta]),
                    },
                },
            ],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();

    // 2. Unauthorized viewer cannot create or retarget an EntityProperty column to
    //    another user's private property definition (#13983).
    let unauth_create = svc
        .apply_storage_ops(
            db,
            viewer(VIEWER),
            OpBatch {
                ops: vec![DatabaseOp::Column {
                    table: table_id,
                    column: ColumnId::generate(),
                    change: ColumnChange::Create {
                        definition: NewColumn::EntityProperty {
                            name: "Leaked".into(),
                            source_column: company_col,
                            target: EntityPropertyTarget::Property {
                                property_id: PropertyId::from_uuid(private_id),
                            },
                        },
                        after: None,
                    },
                }],
                base_versions: HashMap::new(),
            },
        )
        .await;
    assert!(
        matches!(unauth_create, Err(DatabaseError::InvalidOp(_))),
        "expected InvalidOp for unauthorized target property, got {unauth_create:?}"
    );

    let unauth_retarget = svc
        .apply_storage_ops(
            db,
            viewer(VIEWER),
            OpBatch {
                ops: vec![DatabaseOp::Column {
                    table: table_id,
                    column: tier_col,
                    change: ColumnChange::SetEntityProperty {
                        source_column: company_col,
                        target: EntityPropertyTarget::Property {
                            property_id: PropertyId::from_uuid(private_id),
                        },
                    },
                }],
                base_versions: HashMap::new(),
            },
        )
        .await;
    assert!(
        matches!(unauth_retarget, Err(DatabaseError::InvalidOp(_))),
        "expected InvalidOp for unauthorized SetEntityProperty, got {unauth_retarget:?}"
    );

    // 3. Existing bindings and cross-resource relations remain refused with user-facing copy.
    let refused_existing = svc
        .apply_storage_ops(
            db,
            viewer(OWNER),
            OpBatch {
                ops: vec![DatabaseOp::Column {
                    table: table_id,
                    column: ColumnId::generate(),
                    change: ColumnChange::Create {
                        definition: NewColumn::Existing {
                            property: PropertyId::from_uuid(tier_id),
                        },
                        after: None,
                    },
                }],
                base_versions: HashMap::new(),
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(
            &refused_existing,
            DatabaseError::InvalidOp(r)
                if r.reason == "This column type is not supported in this table"
        ),
        "expected clean user-facing refusal, got {refused_existing:?}"
    );

    // 4. storage_tables hydrates live target definitions for authorized viewers and redacts
    //    private definitions for other viewers (and when viewer is None).
    let owner_tables = svc.storage_tables(db, Some(&viewer(OWNER))).await.unwrap();
    let owner_tier = owner_tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == tier_col)
        .unwrap();
    let owner_private = owner_tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == private_col)
        .unwrap();
    assert_eq!(
        owner_tier.entity_property_status,
        Some(EntityPropertyTargetStatus::Available)
    );
    assert_eq!(
        owner_tier.definition.definition.data_type,
        DataType::SelectString
    );
    assert_eq!(owner_tier.definition.property_options.len(), 2);
    assert!(!owner_tier.writable);
    assert_eq!(
        owner_private.entity_property_status,
        Some(EntityPropertyTargetStatus::Available)
    );
    assert_eq!(
        owner_private.definition.definition.data_type,
        DataType::Number
    );

    let viewer_tables = svc.storage_tables(db, Some(&viewer(VIEWER))).await.unwrap();
    let viewer_tier = viewer_tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == tier_col)
        .unwrap();
    let viewer_private = viewer_tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == private_col)
        .unwrap();
    assert_eq!(
        viewer_tier.entity_property_status,
        Some(EntityPropertyTargetStatus::Available)
    );
    assert_eq!(
        viewer_private.entity_property_status,
        Some(EntityPropertyTargetStatus::Restricted)
    );
    assert_eq!(
        viewer_private.definition.definition.data_type,
        DataType::String
    );
    assert!(viewer_private.definition.property_options.is_empty());

    let no_viewer_tables = svc.storage_tables(db, None).await.unwrap();
    let no_viewer_private = no_viewer_tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == private_col)
        .unwrap();
    assert_eq!(
        no_viewer_private.entity_property_status,
        Some(EntityPropertyTargetStatus::Restricted)
    );

    // 5. Attach hydrator and verify per-viewer cell hydration, redaction, filtering, sorting,
    //    and storage_tables_rows.
    let tier_placeholder = owner_tier.column.property_definition_id;
    let private_placeholder = owner_private.column.property_definition_id;
    let mut hydrator_values = HashMap::new();
    hydrator_values.insert(
        (OWNER.to_string(), row_alpha, tier_placeholder),
        PropertyValue::SelectOption(vec![opt_starter_id]),
    );
    hydrator_values.insert(
        (OWNER.to_string(), row_beta, tier_placeholder),
        PropertyValue::SelectOption(vec![opt_enterprise_id]),
    );
    hydrator_values.insert(
        (OWNER.to_string(), row_alpha, private_placeholder),
        PropertyValue::Num(95.0),
    );
    hydrator_values.insert(
        (VIEWER.to_string(), row_alpha, tier_placeholder),
        PropertyValue::SelectOption(vec![opt_starter_id]),
    );
    hydrator_values.insert(
        (VIEWER.to_string(), row_beta, tier_placeholder),
        PropertyValue::SelectOption(vec![opt_enterprise_id]),
    );
    // VIEWER receives no value for private_placeholder (redacted by hydrator).

    let svc = svc.with_entity_property_hydrator(Arc::new(FakeStorageHydrator {
        values: hydrator_values,
    }));

    // Unfiltered page hydrates projected cells per viewer.
    let owner_page = svc
        .storage_rows_projected(
            db,
            table_id,
            Some(&viewer(OWNER)),
            StorageRowsQuery::default(),
            &NoStorageProjection,
        )
        .await
        .unwrap();
    let owner_alpha = owner_page
        .rows
        .iter()
        .find(|r| r.row_id == row_alpha)
        .unwrap();
    assert_eq!(
        owner_alpha.cells.get(&tier_col),
        Some(&PropertyValue::SelectOption(vec![opt_starter_id]))
    );
    assert_eq!(
        owner_alpha.cells.get(&private_col),
        Some(&PropertyValue::Num(95.0))
    );

    let viewer_page = svc
        .storage_rows_projected(
            db,
            table_id,
            Some(&viewer(VIEWER)),
            StorageRowsQuery::default(),
            &NoStorageProjection,
        )
        .await
        .unwrap();
    let viewer_alpha = viewer_page
        .rows
        .iter()
        .find(|r| r.row_id == row_alpha)
        .unwrap();
    assert_eq!(
        viewer_alpha.cells.get(&tier_col),
        Some(&PropertyValue::SelectOption(vec![opt_starter_id]))
    );
    assert_eq!(viewer_alpha.cells.get(&private_col), None);

    // Server-side filter & sort on EntityProperty column in storage_rows_projected.
    let filtered = svc
        .storage_rows_projected(
            db,
            table_id,
            Some(&viewer(VIEWER)),
            StorageRowsQuery {
                query: ViewQuery {
                    filter: Some(FilterGroup {
                        conjunction: Conjunction::And,
                        conditions: vec![FilterNode::Condition(FilterCondition {
                            column: tier_col,
                            test: FilterTest::Options {
                                operator: SetOperator::IsAnyOf,
                                options: vec![OptionId::from_uuid(opt_enterprise_id)],
                            },
                        })],
                    }),
                    sort: Vec::new(),
                },
                ..Default::default()
            },
            &NoStorageProjection,
        )
        .await
        .unwrap();
    assert_eq!(filtered.rows.len(), 1);
    assert_eq!(filtered.rows[0].row_id, row_beta);

    let sorted = svc
        .storage_rows_projected(
            db,
            table_id,
            Some(&viewer(OWNER)),
            StorageRowsQuery {
                query: ViewQuery {
                    filter: None,
                    sort: vec![SortKey {
                        column: tier_col,
                        direction: SortDirection::Ascending,
                    }],
                },
                ..Default::default()
            },
            &NoStorageProjection,
        )
        .await
        .unwrap();
    // Enterprise sorts before Starter, and the pre-seeded blank row sorts NULLS LAST.
    assert_eq!(sorted.rows.len(), 3);
    assert_eq!(
        sorted
            .rows
            .iter()
            .take(2)
            .map(|r| r.row_id)
            .collect::<Vec<_>>(),
        vec![row_beta, row_alpha]
    );

    // storage_tables_rows (used by CRM record Pipelines card & read_rows) also hydrates per viewer.
    let owner_batch = svc
        .storage_tables_rows(
            &[StorageRowsRead {
                database: db,
                table: table_id,
                rows: vec![row_alpha],
            }],
            Some(&viewer(OWNER)),
        )
        .await
        .unwrap();
    assert_eq!(
        owner_batch[0].rows[0].cells.get(&private_col),
        Some(&PropertyValue::Num(95.0))
    );
    let viewer_batch = svc
        .storage_tables_rows(
            &[StorageRowsRead {
                database: db,
                table: table_id,
                rows: vec![row_alpha],
            }],
            Some(&viewer(VIEWER)),
        )
        .await
        .unwrap();
    assert_eq!(viewer_batch[0].rows[0].cells.get(&private_col), None);
    assert_eq!(
        viewer_batch[0].rows[0].cells.get(&tier_col),
        Some(&PropertyValue::SelectOption(vec![opt_starter_id]))
    );
}

#[tokio::test]
async fn undo_set_entity_property_restores_stripped_view_filters_and_delete_undo_refuses_stale_state()
 {
    use databases_types::views::{
        Conjunction, FilterCondition, FilterGroup, FilterNode, FilterTest, TextOperator,
    };

    let seeded = seeded().await;
    let (world, svc, db, table_id) = (
        seeded.world,
        seeded.service,
        seeded.database_id,
        seeded.table_id,
    );

    let team_id = Uuid::new_v4();
    let prop_a = definition(
        "Prop A",
        DataType::String,
        false,
        PropertyOwner::Team { team_id },
    );
    let prop_a_id = prop_a.definition.id;
    let prop_b = definition(
        "Prop B",
        DataType::Number,
        false,
        PropertyOwner::Team { team_id },
    );
    let prop_b_id = prop_b.definition.id;
    {
        let mut w = world.lock().unwrap();
        w.definitions.insert(prop_a_id, prop_a);
        w.definitions.insert(prop_b_id, prop_b);
        w.editable_definitions
            .insert(OWNER.to_string(), vec![prop_a_id, prop_b_id]);
    }

    let doc_col = ColumnId::generate();
    let ep_col = ColumnId::generate();
    let view_id = ViewId::generate();
    let initial_filter = FilterGroup {
        conjunction: Conjunction::And,
        conditions: vec![FilterNode::Condition(FilterCondition {
            column: ep_col,
            test: FilterTest::Text {
                operator: TextOperator::Is,
                value: "Match".into(),
            },
        })],
    };

    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![
                DatabaseOp::Column {
                    table: table_id,
                    column: doc_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Doc".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::Document,
                                multi: false,
                            },
                            options: Vec::new(),
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: ep_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::EntityProperty {
                            name: "Doc Prop".into(),
                            source_column: doc_col,
                            target: EntityPropertyTarget::Property {
                                property_id: PropertyId::from_uuid(prop_a_id),
                            },
                        },
                        after: None,
                    },
                },
                DatabaseOp::View {
                    table: table_id,
                    view: view_id,
                    change: ViewChange::Create {
                        view: NewView {
                            name: "Filtered".into(),
                            query: ViewQuery {
                                filter: Some(initial_filter.clone()),
                                sort: Vec::new(),
                            },
                            layout: RequestedLayout::Table {
                                columns: Vec::new(),
                            },
                            display: None,
                        },
                    },
                },
            ],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();

    // Retargeting ep_col to Number strips the Text filter; undoing must restore it (H3).
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![DatabaseOp::Column {
                table: table_id,
                column: ep_col,
                change: ColumnChange::SetEntityProperty {
                    source_column: doc_col,
                    target: EntityPropertyTarget::Property {
                        property_id: PropertyId::from_uuid(prop_b_id),
                    },
                },
            }],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();
    let retarget_change = world.lock().unwrap().journal.last().unwrap().id;
    let after_retarget = svc.get_database(view(db)).await.unwrap();
    let stripped_view = after_retarget.tables[0]
        .views
        .iter()
        .find(|v| v.id == view_id)
        .unwrap();
    assert_eq!(stripped_view.query.filter, None);

    let undo_retarget = svc
        .undo_change(edit(db), viewer(OWNER), retarget_change)
        .await
        .unwrap();
    assert!(
        matches!(undo_retarget, UndoOutcome::Reverted { .. }),
        "{undo_retarget:?}"
    );
    let after_undo = svc.get_database(view(db)).await.unwrap();
    let restored_view = after_undo.tables[0]
        .views
        .iter()
        .find(|v| v.id == view_id)
        .unwrap();
    assert_eq!(restored_view.query.filter, Some(initial_filter));

    // Delete ep_col, recreate a duplicate (doc_col, prop_a_id), then undo delete -> Refused (M1).
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![DatabaseOp::Column {
                table: table_id,
                column: ep_col,
                change: ColumnChange::Delete,
            }],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();
    let delete_ep_change = world.lock().unwrap().journal.last().unwrap().id;

    let dup_col = ColumnId::generate();
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![DatabaseOp::Column {
                table: table_id,
                column: dup_col,
                change: ColumnChange::Create {
                    definition: NewColumn::EntityProperty {
                        name: "Doc Prop Duplicate".into(),
                        source_column: doc_col,
                        target: EntityPropertyTarget::Property {
                            property_id: PropertyId::from_uuid(prop_a_id),
                        },
                    },
                    after: None,
                },
            }],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();

    let refused_dup = svc
        .undo_change(edit(db), viewer(OWNER), delete_ep_change)
        .await
        .unwrap();
    assert!(
        matches!(refused_dup, UndoOutcome::Refused { .. }),
        "expected UndoOutcome::Refused for duplicate projection, got {refused_dup:?}"
    );

    // Delete duplicate & source doc_col, then undo original ep_col delete -> Refused (M1).
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![
                DatabaseOp::Column {
                    table: table_id,
                    column: dup_col,
                    change: ColumnChange::Delete,
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: doc_col,
                    change: ColumnChange::Delete,
                },
            ],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();

    let refused_missing_src = svc
        .undo_change(edit(db), viewer(OWNER), delete_ep_change)
        .await
        .unwrap();
    assert!(
        matches!(refused_missing_src, UndoOutcome::Refused { .. }),
        "expected UndoOutcome::Refused when source column was deleted, got {refused_missing_src:?}"
    );
}

#[tokio::test]
async fn entity_property_target_name_tracks_live_target_and_source_undo_refuses_while_referenced() {
    use crate::journal::UndoRefusal;

    let seeded = seeded().await;
    let (world, svc, db, table_id) = (
        seeded.world,
        seeded.service,
        seeded.database_id,
        seeded.table_id,
    );

    let team_id = Uuid::new_v4();
    let prop_a = definition(
        "Original Target",
        DataType::String,
        false,
        PropertyOwner::Team { team_id },
    );
    let prop_a_id = prop_a.definition.id;
    let prop_b = definition(
        "Second Target",
        DataType::Number,
        false,
        PropertyOwner::Team { team_id },
    );
    let prop_b_id = prop_b.definition.id;
    {
        let mut w = world.lock().unwrap();
        w.definitions.insert(prop_a_id, prop_a);
        w.definitions.insert(prop_b_id, prop_b);
        w.editable_definitions
            .insert(OWNER.to_string(), vec![prop_a_id, prop_b_id]);
    }

    // Create source column in its own batch so we can attempt to undo its Create.
    let src_col = ColumnId::generate();
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![DatabaseOp::Column {
                table: table_id,
                column: src_col,
                change: ColumnChange::Create {
                    definition: NewColumn::New {
                        name: "Spec Doc".into(),
                        kind: ColumnKind::Entity {
                            target: EntityKind::Document,
                            multi: false,
                        },
                        options: Vec::new(),
                        infer_type: false,
                    },
                    after: None,
                },
            }],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();
    let create_src_change = world.lock().unwrap().journal.last().unwrap().id;

    // Create a second Text column and cast it to Document so we can attempt to undo ChangeType.
    let cast_src_col = ColumnId::generate();
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![DatabaseOp::Column {
                table: table_id,
                column: cast_src_col,
                change: ColumnChange::Create {
                    definition: NewColumn::New {
                        name: "Linked Doc".into(),
                        kind: ColumnKind::Text,
                        options: Vec::new(),
                        infer_type: false,
                    },
                    after: None,
                },
            }],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![DatabaseOp::Column {
                table: table_id,
                column: cast_src_col,
                change: ColumnChange::ChangeType {
                    to: ColumnKind::Entity {
                        target: EntityKind::Document,
                        multi: false,
                    },
                },
            }],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();
    let cast_src_change = world.lock().unwrap().journal.last().unwrap().id;

    // Add entity-property columns referencing both sources with custom column names.
    let ep_col = ColumnId::generate();
    let ep_cast_col = ColumnId::generate();
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![
                DatabaseOp::Column {
                    table: table_id,
                    column: ep_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::EntityProperty {
                            name: "Spec Doc · Custom Label".into(),
                            source_column: src_col,
                            target: EntityPropertyTarget::Property {
                                property_id: PropertyId::from_uuid(prop_a_id),
                            },
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: ep_cast_col,
                    change: ColumnChange::Create {
                        definition: NewColumn::EntityProperty {
                            name: "Linked Doc · Custom Label".into(),
                            source_column: cast_src_col,
                            target: EntityPropertyTarget::Property {
                                property_id: PropertyId::from_uuid(prop_a_id),
                            },
                        },
                        after: None,
                    },
                },
            ],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();

    // H1: entity_property_target_name reflects live target name, not placeholder column name.
    let detail = svc.get_database(view(db)).await.unwrap();
    let ep = detail.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == ep_col)
        .unwrap();
    assert_eq!(ep.name(), "Spec Doc · Custom Label");
    assert_eq!(
        ep.entity_property_target_name.as_deref(),
        Some("Original Target")
    );

    // Renaming target definition live updates entity_property_target_name without changing column name.
    {
        let mut w = world.lock().unwrap();
        w.definitions
            .get_mut(&prop_a_id)
            .unwrap()
            .definition
            .display_name = "Renamed Target".into();
    }
    let detail = svc.get_database(view(db)).await.unwrap();
    let ep = detail.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == ep_col)
        .unwrap();
    assert_eq!(ep.name(), "Spec Doc · Custom Label");
    assert_eq!(
        ep.entity_property_target_name.as_deref(),
        Some("Renamed Target")
    );

    // Retargeting updates entity_property_target_name to the new target.
    svc.apply_ops(
        edit(db),
        viewer(OWNER),
        OpBatch {
            ops: vec![DatabaseOp::Column {
                table: table_id,
                column: ep_col,
                change: ColumnChange::SetEntityProperty {
                    source_column: src_col,
                    target: EntityPropertyTarget::Property {
                        property_id: PropertyId::from_uuid(prop_b_id),
                    },
                },
            }],
            base_versions: HashMap::new(),
        },
    )
    .await
    .unwrap();
    let detail = svc.get_database(view(db)).await.unwrap();
    let ep = detail.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == ep_col)
        .unwrap();
    assert_eq!(
        ep.entity_property_target_name.as_deref(),
        Some("Second Target")
    );

    // Restricted viewer sees None for entity_property_target_name.
    let guest_view = svc
        .get_database(receipt::<ViewAccessLevel>(db, VIEWER, AccessLevel::View))
        .await
        .unwrap();
    let guest_ep = guest_view.tables[0]
        .columns
        .iter()
        .find(|c| c.column.id == ep_col)
        .unwrap();
    assert_eq!(
        guest_ep.entity_property_status,
        Some(EntityPropertyTargetStatus::Restricted)
    );
    assert_eq!(guest_ep.entity_property_target_name, None);

    // M1: Undoing Create or ChangeType on a referenced source column returns Refused(ChangedSince).
    let undo_src_create = svc
        .undo_change(edit(db), viewer(OWNER), create_src_change)
        .await
        .unwrap();
    assert!(
        matches!(
            undo_src_create,
            UndoOutcome::Refused {
                reason: UndoRefusal::ChangedSince,
                ..
            }
        ),
        "expected Refused(ChangedSince) when undoing Create of referenced source, got {undo_src_create:?}"
    );
    let undo_src_cast = svc
        .undo_change(edit(db), viewer(OWNER), cast_src_change)
        .await
        .unwrap();
    assert!(
        matches!(
            undo_src_cast,
            UndoOutcome::Refused {
                reason: UndoRefusal::ChangedSince,
                ..
            }
        ),
        "expected Refused(ChangedSince) when undoing ChangeType of referenced source, got {undo_src_cast:?}"
    );
}

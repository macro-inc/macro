use super::*;
use properties_types::DataType;

#[test]
fn creation_is_private_unless_requested_otherwise() {
    let input: CreatePipeline = serde_json::from_value(serde_json::json!({
        "name": "Renewals", "recordType": "company"
    }))
    .unwrap();
    assert_eq!(input.sharing, PipelineSharing::Private);
    assert_eq!(input.record_type, Some(PipelineRecordType::Company));
    assert_eq!(
        PipelineRecordType::Company.property_type(),
        PropertyEntityType::Company
    );
    assert_eq!(
        PipelineRecordType::Contact.property_type(),
        PropertyEntityType::Contact
    );
}

#[test]
fn a_pipeline_without_a_record_type_starts_like_a_new_database() {
    let input: CreatePipeline = serde_json::from_value(serde_json::json!({
        "name": "Hiring"
    }))
    .unwrap();
    let creator = MacroUserIdStr::try_from("macro|owner@example.com".to_string()).unwrap();
    let blueprint = pipeline_blueprint(Uuid::nil(), creator, input, vec!["Lead".to_owned()]);
    assert_eq!(blueprint.record_type, None);
    let [name] = blueprint.database.columns.as_slice() else {
        panic!("a generic pipeline starts with one column");
    };
    assert_eq!(name.id, blueprint.primary_column_id);
    assert_eq!(name.name, "Name");
    assert_eq!(name.data_type, DataType::String);
    assert_eq!(name.entity_type, None);
    assert!(name.nullable);
    assert!(name.protections.is_empty());
}

#[test]
fn names_are_trimmed_and_limited_by_characters() {
    assert_eq!(name("  Renewals  ").unwrap(), "Renewals");
    assert!(name(" \n ").is_err());
    assert!(name(&"あ".repeat(200)).is_ok());
    assert!(name(&"あ".repeat(201)).is_err());
}

#[test]
fn an_insert_with_client_row_ids_still_names_its_primary_records() {
    use databases_types::{
        CellValue, CellWrite, DatabaseOp, EntityKind, EntityRef, RowId, RowsChange,
    };

    let record = Uuid::parse_str("01900000-0000-7000-8000-0000000000aa").unwrap();
    let pipeline = Pipeline {
        id: Uuid::nil(),
        team_id: Uuid::nil(),
        user_id: "macro|owner@example.com".to_owned(),
        name: "Renewals".to_owned(),
        record_type: Some(PipelineRecordType::Company),
        last_activity_column_id: None,
        commercial_fields: Default::default(),
        default_currency: "USD".to_owned(),
        database_id: DatabaseId::from_uuid(Uuid::nil()),
        table_id: TableId::from_uuid(Uuid::from_u128(1)),
        primary_column_id: ColumnId::from_uuid(Uuid::from_u128(2)),
        sharing: PipelineSharing::Private,
        created_at: DateTime::<Utc>::UNIX_EPOCH,
        trashed_at: None,
    };
    let batch = OpBatch {
        ops: vec![DatabaseOp::Rows {
            table: TableId::from_uuid(Uuid::from_u128(1)),
            change: RowsChange::Insert {
                rows: vec![vec![CellWrite {
                    column: ColumnId::from_uuid(Uuid::from_u128(2)),
                    value: CellValue::Entities(vec![EntityRef {
                        entity_type: EntityKind::Company,
                        entity_id: record.to_string(),
                    }]),
                }]],
                ids: Some(vec![RowId::from_uuid(Uuid::from_u128(3))]),
            },
        }],
        base_versions: HashMap::new(),
    };

    let references = primary_references(&pipeline, PipelineRecordType::Company, &batch).unwrap();

    assert_eq!(references, std::collections::BTreeSet::from([record]));
}

#[test]
fn activity_field_is_company_only_nullable_appended_and_deletable() {
    for record_type in [
        Some(PipelineRecordType::Company),
        Some(PipelineRecordType::Contact),
        None,
    ] {
        let creator = MacroUserIdStr::try_from("macro|owner@example.com".to_string()).unwrap();
        let blueprint = pipeline_blueprint(
            Uuid::nil(),
            creator,
            CreatePipeline {
                name: "Pipeline".into(),
                record_type,
                sharing: PipelineSharing::Private,
            },
            vec![],
        );
        let activity = blueprint
            .database
            .columns
            .iter()
            .find(|column| column.name == "Last Interaction");
        assert_eq!(
            activity.is_some(),
            record_type == Some(PipelineRecordType::Company)
        );
        assert_eq!(
            activity.map(|column| column.id),
            blueprint.last_activity_column_id
        );
        if let Some(activity) = activity {
            assert_eq!(activity.data_type, DataType::Date);
            assert!(activity.nullable);
            assert!(
                !activity
                    .protections
                    .contains(&databases_core::models::ColumnProtection::Delete)
            );
            assert_eq!(blueprint.database.columns.last().unwrap().id, activity.id);
        }
        // Adding the field never changes the primary field used by an unsorted view.
        assert_eq!(
            blueprint.database.columns[0].id,
            blueprint.primary_column_id
        );
    }
}

#[test]
fn imported_activity_names_belong_to_the_imported_fields() {
    let mut imported = activity::column();
    imported.name = "last interaction".into();
    imported.data_type = DataType::Number;
    imported.protections.clear();
    let mut suffixed = activity::column();
    suffixed.data_type = DataType::Number;
    suffixed.protections.clear();
    suffixed.name = "Last Interaction (2)".into();
    let imported_id = imported.id;
    let suffixed_id = suffixed.id;
    let blueprint = import_blueprint(
        Uuid::nil(),
        MacroUserIdStr::try_from("macro|owner@example.com".to_string()).unwrap(),
        CreatePipeline {
            name: "Imported".into(),
            record_type: Some(PipelineRecordType::Company),
            sharing: PipelineSharing::Private,
        },
        vec![],
        vec![imported, suffixed],
        ImportMark {
            request: crate::import_requests::ImportRequest {
                team_id: Uuid::nil(),
                id: Uuid::now_v7(),
            },
            record_id: Uuid::now_v7(),
            completed: true,
            member: None,
        },
    );
    let computed = blueprint
        .database
        .columns
        .iter()
        .find(|column| Some(column.id) == blueprint.last_activity_column_id)
        .unwrap();
    assert_eq!(computed.name, "Last Interaction (3)");
    assert_eq!(computed.data_type, DataType::Date);
    for (id, name) in [
        (imported_id, "last interaction"),
        (suffixed_id, "Last Interaction (2)"),
    ] {
        let found = blueprint
            .database
            .columns
            .iter()
            .find(|column| column.name.eq_ignore_ascii_case(name))
            .unwrap();
        assert_eq!(found.id, id);
        assert_eq!(found.data_type, DataType::Number);
    }
}

use databases_core::models::{DatabaseId, RowId, Table, TableId, TableVersion, ViewId};

use super::*;

#[test]
fn only_layout_operations_add_an_implicit_version_guard() {
    let table = TableDetail {
        table: Table {
            id: TableId::generate(),
            database_id: DatabaseId::generate(),
            name: "Deals".into(),
            position: "80".parse().unwrap(),
            version: TableVersion(7),
        },
        sql_name: "\"Deals\"".into(),
        columns: vec![],
        views: vec![],
    };
    let fields = CommercialFields::default();
    let mut rows = OpBatch::from(vec![DatabaseOp::Rows {
        table: table.table.id,
        change: RowsChange::Update {
            changes: RowChanges::Uniform {
                rows: vec![RowId::generate()],
                cells: vec![CellWrite {
                    column: ColumnId::generate(),
                    value: CellValue::Number(125.0),
                }],
            },
        },
    }]);
    fields.prepare(&table, &mut rows, DEFAULT_CURRENCY).unwrap();
    assert!(rows.base_versions.is_empty());
    rows.base_versions.insert(table.table.id, TableVersion(3));
    fields.prepare(&table, &mut rows, DEFAULT_CURRENCY).unwrap();
    assert_eq!(rows.base_versions[&table.table.id], TableVersion(3));

    let mut layout = OpBatch::from(vec![DatabaseOp::View {
        table: table.table.id,
        view: ViewId::generate(),
        change: ViewChange::Delete,
    }]);
    fields
        .prepare(&table, &mut layout, DEFAULT_CURRENCY)
        .unwrap();
    assert_eq!(layout.base_versions[&table.table.id], TableVersion(7));
    layout.base_versions.insert(table.table.id, TableVersion(3));
    fields
        .prepare(&table, &mut layout, DEFAULT_CURRENCY)
        .unwrap();
    assert_eq!(layout.base_versions[&table.table.id], TableVersion(3));
}

#[test]
fn prepare_supplies_team_default_currency_on_insert_and_preserves_existing_currencies() {
    use chrono::Utc;
    use databases_core::models::{Column, ColumnDetail};
    use databases_types::OptionId;
    use properties_types::{
        service::{
            property_definition::PropertyDefinition,
            property_definition_with_options::PropertyDefinitionWithOptions,
            property_option::PropertyOption,
        },
        shared::property_owner::PropertyOwner,
    };

    let table_id = TableId::generate();
    let make_select = |name: &str, labels: &[&str]| {
        let column_id = ColumnId::generate();
        let definition_id = macro_uuid::generate_uuid_v7();
        let options: Vec<PropertyOption> = labels
            .iter()
            .enumerate()
            .map(|(order, label)| PropertyOption {
                id: macro_uuid::generate_uuid_v7(),
                property_definition_id: definition_id,
                value: PropertyOptionValue::String((*label).into()),
                color: None,
                group: None,
                owner: None,
                source_option_id: None,
                archived: false,
                display_order: i32::try_from(order).unwrap(),
                created_at: Utc::now(),
                updated_at: Utc::now(),
            })
            .collect();
        let detail = ColumnDetail {
            column: Column {
                id: column_id,
                table_id,
                property_definition_id: definition_id,
                position: "80".parse().unwrap(),
                display_name: None,
                infer_type: false,
                config: None,
                protections: vec![],
                nullable: true,
            },
            sql_name: format!("\"{name}\""),
            definition: PropertyDefinitionWithOptions {
                definition: PropertyDefinition {
                    id: definition_id,
                    owner: PropertyOwner::System,
                    display_name: name.into(),
                    data_type: DataType::SelectString,
                    is_multi_select: false,
                    specific_entity_type: None,
                    created_at: Utc::now(),
                    updated_at: Utc::now(),
                    is_system: false,
                    is_metadata: false,
                },
                property_options: options,
            },
            writable: true,
            shared_outside_database: false,
            entity_property_status: None,
            entity_property_target_name: None,
        };
        (column_id, detail)
    };

    let (outcome_id, outcome_col) = make_select("Outcome", &["Open", "Won"]);
    let (currency_id, currency_col) = make_select("Revenue currency", &["USD", "CAD", "EUR"]);
    let cad_option = OptionId::from(
        currency_col
            .definition
            .property_options
            .iter()
            .find(|o| o.value == PropertyOptionValue::String("CAD".into()))
            .unwrap()
            .id,
    );
    let amount_id = ColumnId::generate();
    let table = TableDetail {
        table: Table {
            id: table_id,
            database_id: DatabaseId::generate(),
            name: "Deals".into(),
            position: "80".parse().unwrap(),
            version: TableVersion(1),
        },
        sql_name: "\"Deals\"".into(),
        columns: vec![outcome_col, currency_col],
        views: vec![],
    };
    let fields = CommercialFields {
        outcome: Some(outcome_id),
        money: vec![MoneyColumn {
            amount: amount_id,
            currency: currency_id,
        }],
    };

    let mut batch = OpBatch::from(vec![
        DatabaseOp::Rows {
            table: table_id,
            change: RowsChange::Insert {
                rows: vec![
                    vec![CellWrite {
                        column: amount_id,
                        value: CellValue::Number(500.0),
                    }],
                    vec![
                        CellWrite {
                            column: amount_id,
                            value: CellValue::Number(750.0),
                        },
                        CellWrite {
                            column: currency_id,
                            value: CellValue::Options(vec![OptionRef::Label("EUR".into())]),
                        },
                    ],
                ],
                ids: None,
            },
        },
        DatabaseOp::Rows {
            table: table_id,
            change: RowsChange::Update {
                changes: RowChanges::Uniform {
                    rows: vec![RowId::generate()],
                    cells: vec![CellWrite {
                        column: amount_id,
                        value: CellValue::Number(900.0),
                    }],
                },
            },
        },
    ]);

    fields.prepare(&table, &mut batch, "CAD").unwrap();

    let DatabaseOp::Rows {
        change: RowsChange::Insert { rows, .. },
        ..
    } = &batch.ops[0]
    else {
        panic!("expected insert op");
    };
    assert_eq!(
        rows[0]
            .iter()
            .find(|c| c.column == currency_id)
            .map(|c| &c.value),
        Some(&CellValue::Options(vec![OptionRef::Id(cad_option)]))
    );
    assert_eq!(
        rows[1]
            .iter()
            .find(|c| c.column == currency_id)
            .map(|c| &c.value),
        Some(&CellValue::Options(vec![OptionRef::Label("EUR".into())]))
    );

    let DatabaseOp::Rows {
        change:
            RowsChange::Update {
                changes: RowChanges::Uniform { cells, .. },
            },
        ..
    } = &batch.ops[1]
    else {
        panic!("expected update op");
    };
    assert!(cells.iter().all(|c| c.column != currency_id));
}

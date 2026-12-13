use std::sync::{Arc, Mutex};

use async_graphql::{Context, EmptyMutation, EmptySubscription, ID, Object, Request, Schema};
use chrono::Utc;
use databases_types::position::key_between;
use entity_access_core::models::AccessLevel;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use properties_types::{
    DataType,
    service::{
        property_definition::PropertyDefinition,
        property_definition_with_options::PropertyDefinitionWithOptions,
        property_value::PropertyValue,
    },
    shared::property_owner::PropertyOwner,
};
use serde_json::json;
use uuid::Uuid;
use {
    crm_core::pipelines::AccessiblePipeline, crm_core::pipelines::Pipeline,
    crm_core::pipelines::PipelineEntry, crm_core::pipelines::PipelineRecordType,
    crm_core::pipelines::PipelineSharing,
};
use {
    databases_core::models::Column, databases_core::models::ColumnDetail,
    databases_core::models::ColumnId, databases_core::models::DatabaseId,
    databases_core::models::RowId, databases_core::models::TableId,
};

use crate::{
    CrmGraphqlContext, CrmRecord, GraphqlCrmPipelineEntry, context::CrmPipelineApi,
    load_pipeline_entries, pipeline_entries_loader,
};

/// Answers every requested record with one entry and records each call.
struct FakePipelines {
    entry: PipelineEntry,
    calls: Mutex<Vec<(PipelineRecordType, Vec<Uuid>)>>,
}

impl CrmPipelineApi for FakePipelines {
    fn entries<'a>(
        &'a self,
        _viewer: &'a MacroUserIdStr<'static>,
        record_type: PipelineRecordType,
        records: &'a [Uuid],
    ) -> std::pin::Pin<
        Box<
            dyn Future<Output = Result<Vec<PipelineEntry>, crm_core::pipelines::PipelineError>>
                + Send
                + 'a,
        >,
    > {
        self.calls
            .lock()
            .unwrap()
            .push((record_type, records.to_vec()));
        let entries = records
            .iter()
            .map(|record_id| PipelineEntry {
                record_id: *record_id,
                ..self.entry.clone()
            })
            .collect();
        Box::pin(async move { Ok(entries) })
    }

    fn projects_referenced<'a>(
        &'a self,
        _viewer: &'a MacroUserIdStr<'static>,
        _projects: &'a [String],
    ) -> std::pin::Pin<
        Box<
            dyn Future<
                    Output = Result<
                        Vec<crm_core::pipelines::PipelineRowReference>,
                        crm_core::pipelines::PipelineError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        unimplemented!()
    }
}

fn column(table: TableId, name: &str, data_type: DataType) -> ColumnDetail {
    let definition = Uuid::now_v7();
    ColumnDetail {
        column: Column {
            id: ColumnId::generate(),
            table_id: table,
            property_definition_id: definition,
            position: key_between(None, None).unwrap(),
            config: None,
            display_name: None,
            infer_type: false,
            protections: vec![],
            nullable: true,
        },
        sql_name: format!("\"{name}\""),
        definition: PropertyDefinitionWithOptions {
            definition: PropertyDefinition {
                id: definition,
                owner: PropertyOwner::System,
                display_name: name.into(),
                data_type,
                is_multi_select: false,
                specific_entity_type: None,
                created_at: Utc::now(),
                updated_at: Utc::now(),
                is_system: false,
                is_metadata: false,
            },
            property_options: vec![],
        },
        writable: true,
        shared_outside_database: false,
        entity_property_status: None,
        entity_property_target_name: None,
    }
}

struct Query;

#[Object]
impl Query {
    async fn company(
        &self,
        ctx: &Context<'_>,
        id: ID,
    ) -> async_graphql::Result<Vec<GraphqlCrmPipelineEntry>> {
        load_pipeline_entries(ctx, CrmRecord::Company(id.parse()?)).await
    }

    async fn contact(
        &self,
        ctx: &Context<'_>,
        id: ID,
    ) -> async_graphql::Result<Vec<GraphqlCrmPipelineEntry>> {
        load_pipeline_entries(ctx, CrmRecord::Contact(id.parse()?)).await
    }
}

#[tokio::test]
async fn one_read_per_record_type_answers_every_record_without_its_own_column() {
    let table = TableId::generate();
    let primary = column(table, "Company", DataType::Entity);
    let revenue = column(table, "Revenue", DataType::Number);
    let stage = column(table, "Stage", DataType::SelectString);
    let revenue_id = revenue.column.id;
    let row = RowId::generate();
    let pipeline = Pipeline {
        commercial_fields: Default::default(),
        default_currency: "USD".into(),
        id: Uuid::now_v7(),
        team_id: Uuid::now_v7(),
        name: "Deals".into(),
        user_id: "macro|owner@macro.com".into(),
        record_type: Some(PipelineRecordType::Company),
        last_activity_column_id: None,
        database_id: DatabaseId::generate(),
        table_id: table,
        primary_column_id: primary.column.id,
        sharing: PipelineSharing::Team,
        created_at: Utc::now(),
        trashed_at: None,
    };
    let fake = Arc::new(FakePipelines {
        entry: PipelineEntry {
            row_id: row,
            record_id: Uuid::nil(),
            pipeline: Arc::new(AccessiblePipeline {
                pipeline,
                grant: AccessLevel::View,
            }),
            columns: vec![primary, revenue, stage].into(),
            cells: [(revenue_id, PropertyValue::Num(9600.0))].into(),
        },
        calls: Mutex::default(),
    });
    let viewer = MacroUserIdStr::parse_from_str("macro|viewer@macro.com")
        .unwrap()
        .into_owned();
    let schema = Schema::build(Query, EmptyMutation, EmptySubscription).finish();
    let [first, second, contact] = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
    let fields = "id pipeline { name canEdit } cells { column { name } value { ... on GraphqlNumberPropertyValue { value } } }";
    let response = schema
        .execute(
            Request::new(format!(
                r#"{{ first: company(id: "{first}") {{ {fields} }}
                    second: company(id: "{second}") {{ {fields} }}
                    contact: contact(id: "{contact}") {{ id }} }}"#
            ))
            .data(pipeline_entries_loader(
                CrmGraphqlContext(fake.clone()),
                viewer,
            )),
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let expected = json!([{
        "id": row.into_uuid().to_string(),
        "pipeline": { "name": "Deals", "canEdit": false },
        "cells": [
            { "column": { "name": "Revenue" }, "value": { "value": 9600.0 } },
            { "column": { "name": "Stage" }, "value": null },
        ],
    }]);
    assert_eq!(data["first"], expected);
    assert_eq!(data["second"], expected);
    assert_eq!(data["contact"].as_array().unwrap().len(), 1);

    let mut calls = fake.calls.lock().unwrap().clone();
    calls.sort_by_key(|(record_type, _)| *record_type == PipelineRecordType::Contact);
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].0, PipelineRecordType::Company);
    let mut companies = calls[0].1.clone();
    companies.sort();
    let mut requested = vec![first, second];
    requested.sort();
    assert_eq!(companies, requested);
    assert_eq!(calls[1], (PipelineRecordType::Contact, vec![contact]));
}

#[test]
fn write_error_maps_archived_company_to_conflict() {
    use crate::mutations::write_error;
    use async_graphql::Value;
    use crm_core::model::CrmError;

    let hidden = write_error(CrmError::CompanyHidden);
    // A member can't restore their own archived private company and no other
    // admin sees it, so the refusal promises no restore.
    assert!(
        !hidden.message.to_lowercase().contains("restore"),
        "{}",
        hidden.message
    );
    assert_eq!(
        hidden.extensions.as_ref().and_then(|ext| ext.get("code")),
        Some(&Value::from("CONFLICT"))
    );
    assert_eq!(
        hidden
            .extensions
            .as_ref()
            .and_then(|ext| ext.get("companyArchived")),
        Some(&Value::from(true))
    );
}

#[test]
fn a_read_a_pipeline_keeps_moving_answers_a_conflict() {
    use crate::graphql_error;
    use async_graphql::Value;
    use crm_core::pipelines::PipelineError;
    use databases_core::models::DatabaseError;

    let conflict = graphql_error(PipelineError::Database(DatabaseError::VersionConflict));
    assert_eq!(
        conflict.extensions.as_ref().and_then(|ext| ext.get("code")),
        Some(&Value::from("CONFLICT"))
    );
}

#[tokio::test]
async fn system_default_reflects_pipeline_team_default_currency() {
    use crm_core::pipeline_commercial::{CommercialFields, MoneyColumn};

    let table = TableId::generate();
    let primary = column(table, "Company", DataType::Entity);
    let outcome = column(table, "Outcome", DataType::SelectString);
    let revenue = column(table, "Revenue", DataType::Number);
    let currency = column(table, "Revenue currency", DataType::SelectString);
    let pipeline = Pipeline {
        commercial_fields: CommercialFields {
            outcome: Some(outcome.column.id),
            money: vec![MoneyColumn {
                amount: revenue.column.id,
                currency: currency.column.id,
            }],
        },
        default_currency: "CAD".into(),
        id: Uuid::now_v7(),
        team_id: Uuid::now_v7(),
        name: "Sales".into(),
        user_id: "macro|owner@example.com".into(),
        record_type: Some(PipelineRecordType::Company),
        last_activity_column_id: None,
        database_id: DatabaseId::generate(),
        table_id: table,
        primary_column_id: primary.column.id,
        sharing: PipelineSharing::Team,
        created_at: Utc::now(),
        trashed_at: None,
    };
    let fake = Arc::new(FakePipelines {
        entry: PipelineEntry {
            row_id: RowId::generate(),
            record_id: Uuid::nil(),
            pipeline: Arc::new(AccessiblePipeline {
                pipeline,
                grant: AccessLevel::Edit,
            }),
            columns: vec![primary, outcome, revenue, currency].into(),
            cells: Default::default(),
        },
        calls: Mutex::default(),
    });
    let viewer = MacroUserIdStr::parse_from_str("macro|viewer@example.com")
        .unwrap()
        .into_owned();
    let schema = Schema::build(Query, EmptyMutation, EmptySubscription).finish();
    let company_id = Uuid::now_v7();
    let response = schema
        .execute(
            Request::new(format!(
                r#"{{ company(id: "{company_id}") {{ cells {{ column {{ name systemDefault }} }} }} }}"#
            ))
            .data(pipeline_entries_loader(CrmGraphqlContext(fake), viewer)),
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["company"][0]["cells"],
        json!([
            { "column": { "name": "Outcome", "systemDefault": "Open" } },
            { "column": { "name": "Revenue", "systemDefault": null } },
            { "column": { "name": "Revenue currency", "systemDefault": "CAD" } },
        ])
    );
}

#[test]
fn write_error_codes_private_record_and_phone_refusals() {
    use crate::mutations::write_error;
    use async_graphql::Value;
    use crm_core::model::CrmError;
    use crm_core::record_visibility::PrivateRecordEligibility;

    let extension = |error: CrmError, key: &str| {
        write_error(error)
            .extensions
            .and_then(|extensions| extensions.get(key).cloned())
    };
    for (error, code) in [
        (
            CrmError::PrivateRecordsUnavailable,
            "PRIVATE_RECORDS_UNAVAILABLE",
        ),
        (
            CrmError::PrivateRecordsAvailabilityUnknown,
            "PRIVATE_RECORDS_AVAILABILITY_UNKNOWN",
        ),
        (
            CrmError::ContactPhonesUnavailable,
            "CONTACT_PHONES_UNAVAILABLE",
        ),
        (
            CrmError::ContactPhonesAvailabilityUnknown,
            "CONTACT_PHONES_AVAILABILITY_UNKNOWN",
        ),
    ] {
        assert_eq!(extension(error, "code"), Some(Value::from(code)));
    }
    let refused = CrmError::PrivateRecordRefused(PrivateRecordEligibility::SharedWithOthers);
    assert_eq!(
        extension(refused, "code"),
        Some(Value::from("PRIVATE_RECORD_REFUSED"))
    );
    assert_eq!(
        extension(
            CrmError::PrivateRecordRefused(PrivateRecordEligibility::SharedWithOthers),
            "refusal"
        ),
        Some(Value::from("shared_with_others"))
    );
}

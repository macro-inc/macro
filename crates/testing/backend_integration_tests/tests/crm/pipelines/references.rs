//! A project's Referenced by: the rows of pipelines the viewer can open whose
//! Projects cell names it, read from the references and the pipelines' grants.

use super::*;

const SPRING: &str = "0192c1a0-0000-7000-8000-00000000000a";

fn project_column(p: &Pipeline, column: ColumnId) -> DatabaseOp {
    DatabaseOp::Column {
        table: p.table_id,
        column,
        change: ColumnChange::Create {
            definition: NewColumn::New {
                name: "Project".into(),
                kind: ColumnKind::Entity {
                    target: EntityKind::Initiative,
                    multi: false,
                },
                options: Vec::new(),
                infer_type: false,
            },
            after: None,
        },
    }
}

fn project(column: ColumnId, id: &str) -> serde_json::Value {
    json!({"column": column, "value": {"type": "entities", "value": [{"entityType": "INITIATIVE", "entityId": id}]}})
}

fn insert_row(p: &Pipeline, cells: Vec<serde_json::Value>) -> DatabaseOp {
    serde_json::from_value(
        json!({"kind": "rows", "table": p.table_id, "change": {"kind": "insert", "rows": [cells]}}),
    )
    .unwrap()
}

async fn referencing(s: &Service, viewer: &str) -> Vec<PipelineRowReference> {
    s.rows_referencing(&user(viewer), EntityKind::Initiative, &[SPRING.to_string()])
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_project_lists_the_deals_of_pipelines_the_viewer_can_open(pool: PgPool) {
    let (s, _db, a, team, company) = fixture(&pool).await;
    // Source ids are cached per user across this binary's parallel tests, so
    // the teammate is made for this test alone.
    let teammate = fresh_user(&pool, Some(team)).await;
    let deals = create(&s, team, PipelineRecordType::Company).await;
    let projects = ColumnId::generate();
    write(&s, &a, &deals, vec![project_column(&deals, projects)])
        .await
        .unwrap();
    let deal_cell = json!({"column": deals.primary_column_id, "value": {"type": "entities", "value": [{"entityType": "COMPANY", "entityId": company.to_string()}]}});
    let deal = inserted(
        &write(
            &s,
            &a,
            &deals,
            vec![insert_row(
                &deals,
                vec![deal_cell, project(projects, SPRING)],
            )],
        )
        .await
        .unwrap(),
    );

    let deal_reference = PipelineRowReference {
        referenced_id: SPRING.into(),
        row_id: deal,
        pipeline_id: deals.id,
        pipeline_name: "Renewals".into(),
        record_type: Some(PipelineRecordType::Company),
        record_id: Some(company),
        title: None,
    };
    assert_eq!(referencing(&s, OWNER).await, vec![deal_reference.clone()]);
    // The pipeline is private: a teammate who cannot open it sees nothing.
    assert_eq!(referencing(&s, &teammate).await, vec![]);
    assert_eq!(referencing(&s, OUTSIDER).await, vec![]);

    // Shared with the team, the deal reaches every teammate who can open it.
    s.share(
        access(&a, deals.id, EntityType::CrmPipeline, OWNER).await,
        PipelineSharing::Team,
    )
    .await
    .unwrap();
    assert_eq!(
        referencing(&s, &teammate).await,
        vec![deal_reference.clone()]
    );
    assert_eq!(referencing(&s, OUTSIDER).await, vec![]);

    // A generic pipeline's row is named by its primary column's text.
    let launch = s
        .create(
            team_receipt(team, OWNER),
            CreatePipeline {
                name: "Launch".into(),
                record_type: None,
                sharing: PipelineSharing::Private,
            },
        )
        .await
        .unwrap()
        .pipeline;
    let launch_projects = ColumnId::generate();
    write(
        &s,
        &a,
        &launch,
        vec![project_column(&launch, launch_projects)],
    )
    .await
    .unwrap();
    let site = inserted(
        &write(
            &s,
            &a,
            &launch,
            vec![insert_row(
                &launch,
                vec![
                    json!({"column": launch.primary_column_id, "value": {"type": "text", "value": "Launch site"}}),
                    project(launch_projects, SPRING),
                ],
            )],
        )
        .await
        .unwrap(),
    );
    assert_eq!(
        referencing(&s, OWNER).await,
        vec![
            PipelineRowReference {
                referenced_id: SPRING.into(),
                row_id: site,
                pipeline_id: launch.id,
                pipeline_name: "Launch".into(),
                record_type: None,
                record_id: None,
                title: Some("Launch site".into()),
            },
            deal_reference,
        ]
    );

    // Clearing the deal's Project takes it off the project.
    let clear = serde_json::from_value(json!({
        "kind": "rows",
        "table": deals.table_id,
        "change": {"kind": "update", "changes": {"kind": "uniform", "rows": [deal], "cells": [{"column": projects, "value": {"type": "clear"}}]}},
    }))
    .unwrap();
    write(&s, &a, &deals, vec![clear]).await.unwrap();
    let rows: Vec<RowId> = referencing(&s, OWNER)
        .await
        .into_iter()
        .map(|row| row.row_id)
        .collect();
    assert_eq!(rows, vec![site]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deals_of_pipelines_the_viewer_cannot_open_never_crowd_out_one_it_can(pool: PgPool) {
    let (s, _db, a, team, company) = fixture(&pool).await;
    let teammate = fresh_user(&pool, Some(team)).await;
    // Pipelines named alike list in creation order, so the private one's
    // deals come first.
    let private = create(&s, team, PipelineRecordType::Company).await;
    let shared = create(&s, team, PipelineRecordType::Company).await;
    s.share(
        access(&a, shared.id, EntityType::CrmPipeline, OWNER).await,
        PipelineSharing::Team,
    )
    .await
    .unwrap();
    let deal = |p: &Pipeline, projects: ColumnId| {
        vec![
            json!({"column": p.primary_column_id, "value": {"type": "entities", "value": [{"entityType": "COMPANY", "entityId": company.to_string()}]}}),
            project(projects, SPRING),
        ]
    };
    let private_projects = ColumnId::generate();
    let deals: Vec<serde_json::Value> = (0..=MAX_REFERENCING_PIPELINE_ROWS)
        .map(|_| serde_json::Value::Array(deal(&private, private_projects)))
        .collect();
    write(
        &s,
        &a,
        &private,
        vec![
            project_column(&private, private_projects),
            serde_json::from_value(json!({"kind": "rows", "table": private.table_id, "change": {"kind": "insert", "rows": deals}})).unwrap(),
        ],
    )
    .await
    .unwrap();
    let shared_projects = ColumnId::generate();
    write(
        &s,
        &a,
        &shared,
        vec![project_column(&shared, shared_projects)],
    )
    .await
    .unwrap();
    let shared_deal = inserted(
        &write(
            &s,
            &a,
            &shared,
            vec![insert_row(&shared, deal(&shared, shared_projects))],
        )
        .await
        .unwrap(),
    );

    let listed: Vec<RowId> = referencing(&s, &teammate)
        .await
        .into_iter()
        .map(|row| row.row_id)
        .collect();
    assert_eq!(listed, vec![shared_deal]);
    assert_eq!(
        referencing(&s, OWNER).await.len(),
        MAX_REFERENCING_PIPELINE_ROWS
    );
}

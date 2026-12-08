use super::*;
use {
    crm_core::import_requests::ImportRequest, crm_core::pipelines::records::PipelineRecord,
    crm_core::record_import::CrmRecordImports, crm_core::record_import::ImportedDeal,
    crm_core::record_import::ImportedOutcome,
};

async fn grant_pipeline(pool: &PgPool, pipeline: Uuid, user: &str, level: &str) {
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'crm_pipeline', $2, 'user', $3::text::"AccessLevel")"#,
        pipeline,
        user,
        level
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn deny_crm_access(pool: &PgPool, user: &str) {
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE user_id = $1",
        user
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn agents_name_the_records_of_a_pipeline_shared_with_a_member_without_crm_access(
    pool: PgPool,
) {
    let Fixture {
        workflows,
        acme,
        globex,
        ..
    } = fixture(&pool).await;
    let sales = sales(&workflows, PipelineSharing::Private).await;
    let id = sales.pipeline.pipeline.id;
    workflows
        .add(
            &viewer(OWNER),
            id,
            vec![EntryAddition {
                record: Some(RecordTarget::Id(acme)),
                set: vec![set("Stage", "Demo")],
            }],
            false,
        )
        .await
        .unwrap();
    grant_pipeline(&pool, id, MEMBER, "view").await;
    deny_crm_access(&pool, MEMBER).await;
    let member = viewer(MEMBER);
    let acme_record = PipelineRecord {
        id: acme,
        name: Some("Acme".into()),
        detail: Some("acme.com".into()),
    };

    let found = workflows
        .find(
            &member,
            id,
            EntryQuery {
                limit: 10,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(found.entries.len(), 1);
    assert_eq!(found.entries[0].record.as_ref(), Some(&acme_record));
    let searched = workflows.search_entries(&member, "acme", 10).await.unwrap();
    assert_eq!(searched.len(), 1);
    assert_eq!(searched[0].entries[0].record.as_ref(), Some(&acme_record));

    let by_record = workflows
        .record_entries(&member, &[acme, globex])
        .await
        .unwrap();
    assert_eq!(by_record.len(), 1);
    assert_eq!(by_record[0].entries.len(), 1);
    assert_eq!(by_record[0].entries[0].record.as_ref(), Some(&acme_record));

    let denied = workflows
        .edit(
            &member,
            id,
            PipelineEdit {
                view_sort: Some(PipelineViewSort {
                    view_id: Some(Uuid::now_v7()),
                    sort: Vec::new(),
                }),
                ..Default::default()
            },
        )
        .await;
    // A viewer is refused at the access boundary before resolving the target view.
    assert!(
        matches!(denied, Err(WorkflowError::Access(_))),
        "{denied:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_without_crm_access_cannot_import_another_crm(pool: PgPool) {
    let Fixture {
        workflows,
        pipelines,
        crm,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let sales = sales(&workflows, PipelineSharing::Private).await;
    let id = sales.pipeline.pipeline.id;
    grant_pipeline(&pool, id, MEMBER, "edit").await;
    let imports = CrmRecordImports::new(
        crm.clone(),
        access.clone(),
        Arc::new(Workflows::new(pipelines, crm, access)),
    );
    let member = viewer(MEMBER);
    let team_id = imports.crm_team(&member).await.unwrap().unwrap();
    let request = || ImportRequest {
        team_id,
        id: Uuid::now_v7(),
    };

    deny_crm_access(&pool, MEMBER).await;
    assert_eq!(imports.crm_team(&member).await.unwrap(), None);
    assert!(
        imports
            .create_company(
                &member,
                "Imported Co",
                Some("imported.example.com"),
                request(),
            )
            .await
            .is_err()
    );
    assert!(
        imports
            .create_contact(
                &member,
                "Imported Person",
                &["person@imported.example.com".into()],
                None,
                request(),
            )
            .await
            .is_err()
    );
    assert!(
        imports
            .create_deal_pipeline(&member, "Imported deals", &["Open".into()], request())
            .await
            .is_err()
    );
    assert!(
        imports
            .add_deal_entry(
                &member,
                id,
                &ImportedDeal {
                    company: acme,
                    name: "Renewal".into(),
                    stage: None,
                    outcome: ImportedOutcome::Open,
                    amount: None,
                    close_date: None,
                    owner: None,
                    link: "https://crm.example.com/deals/1".into(),
                },
                request(),
            )
            .await
            .is_err()
    );
    let found = workflows
        .find(
            &member,
            id,
            EntryQuery {
                limit: 10,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(found.entries.is_empty());
    // A refused import leaves no receipt behind.
    let receipts = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM crm_import_requests"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(receipts, 0);
}

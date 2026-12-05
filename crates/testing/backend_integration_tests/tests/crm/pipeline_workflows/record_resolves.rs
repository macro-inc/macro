//! What a record an import recorded (a stopped write's marker, a teammate's
//! link) is now, read the way a receipt's replay reads it.

use super::*;
use crm_core::import_requests::ImportRequest;
use {
    crm_core::record_import::CrmRecordImports, crm_core::record_import::ImportTarget,
    crm_core::record_import::Imported, crm_core::record_import::ImportedDeal,
    crm_core::record_import::ImportedOutcome, crm_core::record_import::Resolved,
};

fn made(imported: Imported) -> Uuid {
    imported.record().expect("the record is unavailable")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recorded_records_resolve_to_what_they_are_now(pool: PgPool) {
    let Fixture {
        pipelines,
        crm,
        access,
        globex,
        sam,
        ..
    } = fixture(&pool).await;
    let workflows = Arc::new(Workflows::new(pipelines, crm.clone(), access.clone()));
    let imports = CrmRecordImports::new(crm, access.clone(), workflows.clone());
    let owner = viewer(OWNER);
    let team = access
        .get_user_team(&owner.user_id)
        .await
        .unwrap()
        .unwrap()
        .team_id;
    let request = || ImportRequest {
        team_id: team,
        id: Uuid::now_v7(),
    };

    // A company merged into Globex.
    let merged = made(
        imports
            .create_company(&owner, "Merged Co", Some("merged.example.com"), request())
            .await
            .unwrap(),
    );
    let merge = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_merges (
             id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result
         )
         VALUES ($1, $2, $3, 'company', $1, '', $4, ARRAY[$5]::uuid[], '{}')",
        merge,
        team,
        OWNER,
        globex,
        merged,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!("DELETE FROM crm_companies WHERE id = $1", merged)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO crm_company_aliases (retired_id, company_id, merge_id) VALUES ($1, $2, $3)",
        merged,
        globex,
        merge,
    )
    .execute(&pool)
    .await
    .unwrap();
    // A deleted contact.
    let deleted = made(
        imports
            .create_contact(
                &owner,
                "Pat Doe",
                &["pat@deleted.example.com".into()],
                None,
                request(),
            )
            .await
            .unwrap(),
    );
    sqlx::query!("DELETE FROM crm_contacts WHERE id = $1", deleted)
        .execute(&pool)
        .await
        .unwrap();
    // A pipeline with one entry still in it and one removed, and a pipeline
    // trashed since.
    let pipeline = made(
        imports
            .create_deal_pipeline(&owner, "Imported deals", &["Open".into()], request())
            .await
            .unwrap(),
    );
    let deal = |link: &str| ImportedDeal {
        company: globex,
        name: "Renewal".into(),
        stage: None,
        outcome: ImportedOutcome::Open,
        amount: None,
        close_date: None,
        owner: None,
        link: link.into(),
    };
    let kept = made(
        imports
            .add_deal_entry(
                &owner,
                pipeline,
                &deal("https://crm.example.com/1"),
                request(),
            )
            .await
            .unwrap(),
    );
    let removed = made(
        imports
            .add_deal_entry(
                &owner,
                pipeline,
                &deal("https://crm.example.com/2"),
                request(),
            )
            .await
            .unwrap(),
    );
    workflows
        .remove(
            &owner,
            pipeline,
            vec![EntryTarget::Entry(
                databases_core::models::RowId::from_uuid(removed),
            )],
        )
        .await
        .unwrap();
    let trashed = made(
        imports
            .create_deal_pipeline(&owner, "Old deals", &["Open".into()], request())
            .await
            .unwrap(),
    );
    sqlx::query!(
        "UPDATE crm_pipeline_entities SET trashed_at = now() WHERE id = $1",
        trashed
    )
    .execute(&pool)
    .await
    .unwrap();

    let resolve = async |target| imports.resolve(&owner, team, target).await.unwrap();

    assert_eq!(
        resolve(ImportTarget::Company(merged)).await,
        Resolved::Live(globex)
    );
    assert_eq!(
        resolve(ImportTarget::Contact(sam)).await,
        Resolved::Live(sam)
    );
    assert_eq!(
        resolve(ImportTarget::Contact(deleted)).await,
        Resolved::Unavailable
    );
    assert_eq!(
        resolve(ImportTarget::Pipeline(pipeline)).await,
        Resolved::Live(pipeline)
    );
    assert_eq!(
        resolve(ImportTarget::Pipeline(trashed)).await,
        Resolved::Unavailable
    );
    assert_eq!(
        resolve(ImportTarget::DealEntry {
            pipeline,
            row: kept
        })
        .await,
        Resolved::Live(kept)
    );
    assert_eq!(
        resolve(ImportTarget::DealEntry {
            pipeline,
            row: removed
        })
        .await,
        Resolved::Unavailable
    );
    // Written for a team the user is no longer in: a team change, whatever
    // the record.
    for target in [
        ImportTarget::Company(globex),
        ImportTarget::Pipeline(pipeline),
    ] {
        let moved = imports
            .resolve(&owner, Uuid::now_v7(), target)
            .await
            .unwrap_err();
        assert!(moved.team_changed(), "{moved:?}");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_resume_whose_pipeline_stays_locked_is_contended_and_retriable(pool: PgPool) {
    let Fixture {
        pipelines,
        crm,
        access,
        globex,
        ..
    } = fixture(&pool).await;
    let workflows = Arc::new(Workflows::new(pipelines, crm.clone(), access.clone()));
    let imports = CrmRecordImports::new(crm, access.clone(), workflows);
    let owner = viewer(OWNER);
    let team = access
        .get_user_team(&owner.user_id)
        .await
        .unwrap()
        .unwrap()
        .team_id;
    let request = || ImportRequest {
        team_id: team,
        id: Uuid::now_v7(),
    };
    let pipeline = made(
        imports
            .create_deal_pipeline(&owner, "Imported deals", &["Open".into()], request())
            .await
            .unwrap(),
    );
    let entry = made(
        imports
            .add_deal_entry(
                &owner,
                pipeline,
                &ImportedDeal {
                    company: globex,
                    name: "Renewal".into(),
                    stage: None,
                    outcome: ImportedOutcome::Open,
                    amount: None,
                    close_date: None,
                    owner: None,
                    link: "https://crm.example.com/1".into(),
                },
                request(),
            )
            .await
            .unwrap(),
    );
    // A pipeline write holds the row past the resume's five-second lock
    // timeout: it is released only once the resume has answered.
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM crm_pipeline_entities WHERE id = $1 FOR NO KEY UPDATE",
        pipeline
    )
    .fetch_one(&mut *held)
    .await
    .unwrap();

    let resumed = imports
        .resolve(
            &owner,
            team,
            ImportTarget::DealEntry {
                pipeline,
                row: entry,
            },
        )
        .await;
    held.rollback().await.unwrap();

    let error = resumed.unwrap_err();
    assert_eq!(error.import_error_kind(), "contended", "{error:?}");
    assert!(!error.team_changed());
    // Retried once the lock is gone, the same target resolves.
    assert_eq!(
        imports
            .resolve(
                &owner,
                team,
                ImportTarget::DealEntry {
                    pipeline,
                    row: entry,
                },
            )
            .await
            .unwrap(),
        Resolved::Live(entry)
    );
}

//! Another CRM's imports: each create request makes its pipeline or entry
//! once, and a replay never changes what the user made of it since.

use super::*;
use crm_core::import_requests::ImportRequest;
use {crm_core::pipelines::ImportEntryWrite, crm_core::pipelines::requirements::StageRequirement};

async fn request(access: &Access, viewer: &Viewer) -> ImportRequest {
    let membership = access
        .get_user_team(&viewer.user_id)
        .await
        .unwrap()
        .unwrap();
    ImportRequest {
        team_id: membership.team_id,
        id: Uuid::now_v7(),
    }
}

fn everything() -> EntryQuery {
    EntryQuery {
        filters: Vec::new(),
        records: Vec::new(),
        search: None,
        sort: None,
        limit: 50,
    }
}

fn deals() -> NewPipeline {
    NewPipeline {
        name: "Imported deals".into(),
        record_type: Some(PipelineRecordType::Company),
        sharing: PipelineSharing::Team,
        stages: vec!["Open".into(), "Won".into()],
        fields: vec![NewField {
            name: "Source link".into(),
            kind: NewFieldKind::Link,
            options: Vec::new(),
        }],
    }
}

fn live(imported: ImportedPipelineOverview) -> (PipelineOverview, bool) {
    match imported {
        ImportedPipelineOverview::Live { overview, replayed } => (*overview, replayed),
        ImportedPipelineOverview::Unavailable => panic!("the pipeline is unavailable"),
    }
}

fn stages(overview: &PipelineOverview) -> Vec<String> {
    overview
        .field("Stage")
        .unwrap()
        .options
        .iter()
        .map(|(_, label)| label.clone())
        .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_imported_pipeline_is_made_whole_and_a_replay_leaves_the_users_changes(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let request = request(&access, &owner).await;

    let (made, replayed) = live(
        workflows
            .import_pipeline(&owner, deals(), request)
            .await
            .unwrap(),
    );
    assert!(!replayed);
    assert_eq!(stages(&made), ["Open", "Won"]);
    assert!(made.field("Source link").is_ok());
    let id = made.pipeline.pipeline.id;
    // The user works in it: a stage relabeled, a field renamed, an entry at
    // that stage.
    workflows
        .add(
            &owner,
            id,
            vec![EntryAddition {
                record: Some(RecordTarget::Id(acme)),
                set: vec![set("Stage", "Won")],
            }],
            false,
        )
        .await
        .unwrap();
    workflows
        .edit(
            &owner,
            id,
            PipelineEdit {
                rename_fields: vec![("Source link".into(), "Link".into())],
                rename_options: vec![("Stage".into(), "Won".into(), "Closed won".into())],
                ..Default::default()
            },
        )
        .await
        .unwrap();

    let (again, replayed) = live(
        workflows
            .import_pipeline(&owner, deals(), request)
            .await
            .unwrap(),
    );

    assert!(replayed);
    assert_eq!(again.pipeline.pipeline.id, id);
    assert_eq!(stages(&again), ["Open", "Closed won"]);
    assert!(again.field("Link").is_ok());
    assert!(again.field("Source link").is_err());
    let found = workflows.find(&owner, id, everything()).await.unwrap();
    assert_eq!(found.matched, 1);
    assert_eq!(
        field(&found.entries[0], "Stage"),
        labels("Closed won").as_ref()
    );
    // A member of the team replaying it gets the same pipeline.
    let (members, _) = live(
        workflows
            .import_pipeline(&viewer(MEMBER), deals(), request)
            .await
            .unwrap(),
    );
    assert_eq!(members.pipeline.pipeline.id, id);
    // Another request makes another pipeline.
    let (other, _) = live(
        workflows
            .import_pipeline(&owner, deals(), self::request(&access, &owner).await)
            .await
            .unwrap(),
    );
    assert_ne!(other.pipeline.pipeline.id, id);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_trashed_imported_pipeline_is_unavailable_not_made_again(pool: PgPool) {
    let Fixture {
        workflows,
        pipelines,
        access,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let request = request(&access, &owner).await;
    let (made, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request)
            .await
            .unwrap(),
    );
    let id = made.pipeline.pipeline.id;
    pipelines
        .set_trashed(
            access
                .generate_entity_access_receipt(
                    &owner.user_id,
                    None,
                    &id.to_string(),
                    EntityType::CrmPipeline,
                )
                .await
                .unwrap(),
            true,
        )
        .await
        .unwrap();

    let again = workflows
        .import_pipeline(&owner, deals(), request)
        .await
        .unwrap();

    assert!(matches!(again, ImportedPipelineOverview::Unavailable));
    let count = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM crm_pipeline_entities")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_imports_of_one_pipeline_make_one(pool: PgPool) {
    let Fixture {
        workflows, access, ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let member = viewer(MEMBER);
    let request = request(&access, &owner).await;

    let (first, second) = tokio::join!(
        workflows.import_pipeline(&owner, deals(), request),
        workflows.import_pipeline(&member, deals(), request),
    );

    let (first, _) = live(first.unwrap());
    let (second, _) = live(second.unwrap());
    assert_eq!(first.pipeline.pipeline.id, second.pipeline.pipeline.id);
    assert_eq!(stages(&second), ["Open", "Won"]);
    let count = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM crm_pipeline_entities")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_import_planned_for_another_team_is_refused_as_a_team_change(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let elsewhere = ImportRequest {
        team_id: Uuid::now_v7(),
        id: Uuid::now_v7(),
    };

    let refused = workflows
        .import_pipeline(&owner, deals(), elsewhere)
        .await
        .unwrap_err();
    let entry = workflows
        .import_entry(
            &owner,
            pipeline.pipeline.pipeline.id,
            deal(acme, "https://crm.example.com/1"),
            elsewhere,
        )
        .await
        .unwrap_err();

    assert!(
        matches!(refused, WorkflowError::Crm(CrmError::ImportTeamChanged)),
        "{refused:?}"
    );
    assert!(
        matches!(entry, WorkflowError::Crm(CrmError::ImportTeamChanged)),
        "{entry:?}"
    );
    let count = sqlx::query_scalar!(
        "SELECT count(*) AS \"n!\" FROM crm_import_requests WHERE team_id <> $1",
        pipeline.pipeline.pipeline.team_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 0);
}

fn deal(company: Uuid, link: &str) -> EntryAddition {
    EntryAddition {
        record: Some(RecordTarget::Id(company)),
        set: vec![set("Source link", link)],
    }
}

fn row(imported: ImportedEntry) -> Uuid {
    match imported {
        ImportedEntry::Live { row, .. } => row,
        ImportedEntry::Unavailable => panic!("the entry is unavailable"),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_imported_entry_is_added_once_per_request(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let renewal = request(&access, &owner).await;
    let upsell = request(&access, &owner).await;
    let member = viewer(MEMBER);

    let (first, second) = tokio::join!(
        workflows.import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal),
        workflows.import_entry(
            &member,
            id,
            deal(acme, "https://crm.example.com/1"),
            renewal
        ),
    );
    let again = workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await
        .unwrap();
    let other = workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/2"), upsell)
        .await
        .unwrap();

    let made = row(first.unwrap());
    assert_eq!(row(second.unwrap()), made);
    assert_eq!(
        again,
        ImportedEntry::Live {
            row: made,
            replayed: true
        }
    );
    assert_ne!(row(other), made);
    let found = workflows.find(&owner, id, everything()).await.unwrap();
    // One entry per deal, both tracking Acme.
    assert_eq!(found.matched, 2);
    assert_eq!(
        workflows.imported_entry(&owner, id, renewal).await.unwrap(),
        Some(ImportedEntry::Live {
            row: made,
            replayed: true
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_imported_entry_is_unavailable_not_added_again(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let renewal = request(&access, &owner).await;
    let made = row(workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await
        .unwrap());
    // The user deletes the entry before the import recorded it.
    workflows
        .remove(
            &owner,
            id,
            vec![EntryTarget::Entry(
                databases::domain::models::RowId::from_uuid(made),
            )],
        )
        .await
        .unwrap();

    let again = workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await
        .unwrap();

    assert_eq!(again, ImportedEntry::Unavailable);
    assert_eq!(
        workflows.imported_entry(&owner, id, renewal).await.unwrap(),
        Some(ImportedEntry::Unavailable)
    );
    let found = workflows.find(&owner, id, everything()).await.unwrap();
    assert_eq!(found.matched, 0);
}

/// Fails the stamp of every deal entry receipt, as a stop between the row and
/// its receipt would.
async fn fail_entry_stamps(pool: &PgPool) {
    sqlx::query!(
        "CREATE FUNCTION fail_entry_stamp() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             IF NEW.kind = 'deal_entry' AND NEW.made_at IS NOT NULL AND OLD.made_at IS NULL THEN
                 RAISE EXCEPTION 'stopped before the receipt';
             END IF;
             RETURN NEW;
         END $$",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "CREATE TRIGGER fail_entry_stamp BEFORE UPDATE ON crm_import_requests
         FOR EACH ROW EXECUTE FUNCTION fail_entry_stamp()",
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deal_entry_and_its_receipt_commit_together(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let member = viewer(MEMBER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let renewal = request(&access, &owner).await;
    fail_entry_stamps(&pool).await;

    let stopped = workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await;

    assert!(stopped.is_err());
    // Nothing of the stopped write is left: no row for a replay to miss.
    assert_eq!(
        workflows
            .find(&owner, id, everything())
            .await
            .unwrap()
            .matched,
        0
    );
    sqlx::query!("DROP TRIGGER fail_entry_stamp ON crm_import_requests")
        .execute(&pool)
        .await
        .unwrap();
    // A teammate taking over, then the first writer, add it once.
    let taken_over = row(workflows
        .import_entry(
            &member,
            id,
            deal(acme, "https://crm.example.com/1"),
            renewal,
        )
        .await
        .unwrap());
    let again = workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await
        .unwrap();
    assert_eq!(
        again,
        ImportedEntry::Live {
            row: taken_over,
            replayed: true
        }
    );
    assert_eq!(
        workflows
            .find(&owner, id, everything())
            .await
            .unwrap()
            .matched,
        1
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_imported_entry_replays_as_itself_after_its_link_is_edited(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let renewal = request(&access, &owner).await;
    let made = row(workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await
        .unwrap());
    workflows
        .update(
            &owner,
            id,
            vec![EntryUpdate {
                target: EntryTarget::Entry(databases::domain::models::RowId::from_uuid(made)),
                set: vec![set("Source link", "https://crm.example.com/edited")],
            }],
            None,
        )
        .await
        .unwrap();

    let again = workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await
        .unwrap();

    assert_eq!(
        again,
        ImportedEntry::Live {
            row: made,
            replayed: true
        }
    );
    let found = workflows.find(&owner, id, everything()).await.unwrap();
    assert_eq!(found.matched, 1);
    assert_eq!(
        field(&found.entries[0], "Source link"),
        Some(&FieldValue::Links(vec![
            "https://crm.example.com/edited".into()
        ]))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_entry_of_a_trashed_imported_pipeline_is_unavailable(pool: PgPool) {
    let Fixture {
        workflows,
        pipelines,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let renewal = request(&access, &owner).await;
    row(workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await
        .unwrap());
    pipelines
        .set_trashed(
            access
                .generate_entity_access_receipt(
                    &owner.user_id,
                    None,
                    &id.to_string(),
                    EntityType::CrmPipeline,
                )
                .await
                .unwrap(),
            true,
        )
        .await
        .unwrap();

    let again = workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await
        .unwrap();

    assert_eq!(again, ImportedEntry::Unavailable);
    assert_eq!(
        workflows.imported_entry(&owner, id, renewal).await.unwrap(),
        Some(ImportedEntry::Unavailable)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_entry_for_a_company_the_member_cannot_see_reserves_nothing(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let member = viewer(MEMBER);
    // A team pipeline the member may edit, for a company hidden from them.
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    sqlx::query!("UPDATE crm_companies SET hidden = true WHERE id = $1", acme)
        .execute(&pool)
        .await
        .unwrap();

    let refused = workflows
        .import_entry(
            &member,
            id,
            deal(acme, "https://crm.example.com/1"),
            request(&access, &member).await,
        )
        .await;

    assert!(refused.is_err());
    let entries = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_import_requests WHERE kind = 'deal_entry'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(entries, 0);
    assert_eq!(
        workflows
            .find(&owner, id, everything())
            .await
            .unwrap()
            .matched,
        0
    );
}

/// Merge company `retired` into `survivor`, as CRM's merge leaves them.
async fn merge_into(pool: &PgPool, retired: Uuid, survivor: Uuid) {
    let merge = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_merges (
             id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result
         )
         SELECT $1, team_id, $2, 'company', $1, '', id, ARRAY[$3]::uuid[], '{}' FROM crm_companies WHERE id = $4",
        merge,
        OWNER,
        retired,
        survivor,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!("DELETE FROM crm_companies WHERE id = $1", retired)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO crm_company_aliases (retired_id, company_id, merge_id) VALUES ($1, $2, $3)",
        retired,
        survivor,
        merge,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn company(pool: &PgPool, team: Uuid, name: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, custom_name, first_interaction, last_interaction)
         VALUES ($1, $2, $3, now(), now())",
        id,
        team,
        name
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deal_for_a_merged_company_tracks_its_survivor(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        globex,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let member = viewer(MEMBER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let team = pipeline.pipeline.pipeline.team_id;
    // An earlier import recorded a company that was merged into Globex since.
    let retired = company(&pool, team, "Globex old").await;
    merge_into(&pool, retired, globex).await;

    let added = row(workflows
        .import_entry(
            &member,
            id,
            deal(retired, "https://crm.example.com/1"),
            request(&access, &member).await,
        )
        .await
        .unwrap());

    let found = workflows.find(&owner, id, everything()).await.unwrap();
    assert_eq!(found.matched, 1);
    assert_eq!(found.entries[0].entry_id.into_uuid(), added);
    assert_eq!(found.entries[0].record.as_ref().unwrap().id, globex);

    // A survivor the member cannot see is refused, reserving nothing.
    let other_retired = company(&pool, team, "Globex older").await;
    merge_into(&pool, other_retired, globex).await;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = true WHERE id = $1",
        globex
    )
    .execute(&pool)
    .await
    .unwrap();
    let hidden_request = request(&access, &member).await;
    let refused = workflows
        .import_entry(
            &member,
            id,
            deal(other_retired, "https://crm.example.com/2"),
            hidden_request,
        )
        .await;
    assert!(refused.is_err());
    let reserved = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_import_requests WHERE request_id = $1"#,
        hidden_request.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reserved, 0);
}

/// The batch a writer that read the request before another made it applies:
/// the entry's row at its reserved id, tracking `company`, at `stage`.
fn stale_entry_batch(
    overview: &PipelineOverview,
    company: Uuid,
    stage: Option<databases_types::OptionId>,
    row: Uuid,
) -> databases::domain::models::OpBatch {
    use databases_types::{CellValue, CellWrite, DatabaseOp, EntityRef, OptionRef, RowsChange};
    let pipeline = &overview.pipeline.pipeline;
    let mut cells = vec![CellWrite {
        column: pipeline.primary_column_id,
        value: CellValue::Entities(vec![EntityRef {
            entity_type: PipelineRecordType::Company.entity_kind(),
            entity_id: company.to_string(),
        }]),
    }];
    if let Some(stage) = stage {
        cells.push(CellWrite {
            column: overview.field("Stage").unwrap().id,
            value: CellValue::Options(vec![OptionRef::Id(stage)]),
        });
    }
    databases::domain::models::OpBatch::from(vec![DatabaseOp::Rows {
        table: pipeline.table_id,
        change: RowsChange::Insert {
            rows: vec![cells],
            ids: Some(vec![databases::domain::models::RowId::from_uuid(row)]),
        },
    }])
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stale_deal_writer_replays_past_a_changed_reference_or_stage_rule(pool: PgPool) {
    let Fixture {
        workflows,
        pipelines,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let member = viewer(MEMBER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let renewal = request(&access, &owner).await;
    // The winner made and stamped the entry.
    let made = row(workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await
        .unwrap());
    let edit = |user: &Viewer| {
        let access = access.clone();
        let user = user.user_id.clone();
        async move {
            access
                .generate_entity_access_receipt::<EditAccessLevel>(
                    &user,
                    None,
                    &id.to_string(),
                    EntityType::CrmPipeline,
                )
                .await
                .unwrap()
        }
    };
    // Then a stage rule was added: Won now needs a Source link.
    let won = pipeline
        .field("Stage")
        .unwrap()
        .options
        .iter()
        .find(|(_, label)| label == "Won")
        .unwrap()
        .0;
    pipelines
        .set_stage_requirement(
            edit(&owner).await,
            StageRequirement {
                stage_column_id: pipeline.field("Stage").unwrap().id,
                stage_id: won,
                required_column_ids: vec![pipeline.field("Source link").unwrap().id],
            },
        )
        .await
        .unwrap();

    // The waiter, which read the request before it was made, writes a batch
    // the new rule refuses.
    let under_the_guard = pipelines
        .apply_import_entry(
            edit(&member).await,
            Some(bot_id::MACRO_AI_BOT_ID),
            stale_entry_batch(&pipeline, acme, Some(won), made),
            renewal,
            made,
        )
        .await
        .unwrap();
    // And with the company hidden from it, refused before the guard.
    sqlx::query!("UPDATE crm_companies SET hidden = true WHERE id = $1", acme)
        .execute(&pool)
        .await
        .unwrap();
    let before_the_guard = pipelines
        .apply_import_entry(
            edit(&member).await,
            Some(bot_id::MACRO_AI_BOT_ID),
            stale_entry_batch(&pipeline, acme, None, made),
            renewal,
            made,
        )
        .await
        .unwrap();

    assert!(matches!(under_the_guard, ImportEntryWrite::Made(_)));
    assert!(matches!(before_the_guard, ImportEntryWrite::Made(_)));
    assert_eq!(
        workflows
            .find(&owner, id, everything())
            .await
            .unwrap()
            .matched,
        1
    );
}

/// Returns once another backend waits on a lock that backend `holder` holds,
/// or panics at `deadline`. Each check is one query; nothing sleeps.
async fn waited_on(pool: &PgPool, holder: i32, deadline: tokio::time::Instant) {
    while tokio::time::Instant::now() < deadline {
        let waiting = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM pg_stat_activity
                   WHERE wait_event_type = 'Lock' AND $1 = ANY (pg_blocking_pids(pid))
               ) AS "waiting!""#,
            holder
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting {
            return;
        }
    }
    panic!("no backend waited on backend {holder}'s locks before the deadline");
}

/// Hold `pipeline`'s row until `trash` commits it trashed, once a replay
/// waits on it after its first read of the pipeline.
async fn trash_while_waited_on<T>(
    pool: &PgPool,
    pipeline: Uuid,
    replay: impl std::future::Future<Output = T>,
) -> T {
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM crm_pipeline_entities WHERE id = $1 FOR UPDATE",
        pipeline
    )
    .fetch_one(&mut *held)
    .await
    .unwrap();
    let holder = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *held)
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let joined = tokio::time::timeout_at(deadline, async {
        tokio::join!(replay, async {
            waited_on(pool, holder, deadline).await;
            sqlx::query!(
                "UPDATE crm_pipeline_entities SET trashed_at = now() WHERE id = $1",
                pipeline
            )
            .execute(&mut *held)
            .await
            .unwrap();
            held.commit().await.unwrap();
        })
    })
    .await;
    let Ok((replayed, _)) = joined else {
        panic!("the replay never waited on the pipeline before the deadline");
    };
    replayed
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pipeline_trashed_while_its_replay_reads_it_is_unavailable(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let pipeline_request = request(&access, &owner).await;
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), pipeline_request)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let renewal = request(&access, &owner).await;
    row(workflows
        .import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal)
        .await
        .unwrap());

    let entry =
        trash_while_waited_on(&pool, id, workflows.imported_entry(&owner, id, renewal)).await;

    assert_eq!(entry.unwrap(), Some(ImportedEntry::Unavailable));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pipeline_trashed_while_its_overview_replays_is_unavailable(pool: PgPool) {
    let Fixture {
        workflows, access, ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let pipeline_request = request(&access, &owner).await;
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), pipeline_request)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;

    let replay = trash_while_waited_on(
        &pool,
        id,
        workflows.imported_pipeline(&owner, pipeline_request),
    )
    .await;

    assert!(
        matches!(replay, Ok(Some(ImportedPipelineOverview::Unavailable))),
        "{replay:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_moved_while_their_pipeline_is_provisioned_makes_nothing(pool: PgPool) {
    let Fixture {
        workflows, access, ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let request = request(&access, &owner).await;
    let elsewhere = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Elsewhere', $2)",
        elsewhere,
        MEMBER
    )
    .execute(&pool)
    .await
    .unwrap();
    // The request is reserved already, so the writer's reservation takes no
    // lock on the team row (it inserts nothing), and the first wait on that
    // row is inside its provisioning transaction, after every check outside
    // it.
    sqlx::query!(
        "INSERT INTO crm_import_requests (team_id, request_id, kind, record_id) VALUES ($1, $2, 'pipeline', $3)",
        request.team_id,
        request.id,
        Uuid::now_v7()
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM team WHERE id = $1 FOR UPDATE",
        request.team_id
    )
    .fetch_one(&mut *held)
    .await
    .unwrap();
    let holder = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *held)
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);

    let joined = tokio::time::timeout_at(deadline, async {
        tokio::join!(workflows.import_pipeline(&owner, deals(), request), async {
            waited_on(&pool, holder, deadline).await;
            // The member moves to another team meanwhile.
            sqlx::query!(
                "UPDATE team_user SET team_id = $1 WHERE user_id = $2",
                elsewhere,
                OWNER
            )
            .execute(&pool)
            .await
            .unwrap();
            held.commit().await.unwrap();
        })
    })
    .await;
    let Ok((moved, _)) = joined else {
        panic!("the provisioning never waited on the team row before the deadline");
    };

    let moved = moved.unwrap_err();
    assert!(moved.team_changed(), "{moved:?}");
    let pipelines = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM crm_pipeline_entities"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(pipelines, 0);
    let made = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_import_requests WHERE made_at IS NOT NULL"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(made, 0);
}

/// The owner's team receipt, minted while they are still in the team.
async fn owner_team(access: &Access) -> CrmTeamReceipt<MemberTeamRole> {
    let owner = viewer(OWNER);
    let membership = access.get_user_team(&owner.user_id).await.unwrap().unwrap();
    CrmTeamReceipt::from_team_receipt(
        EntityAccessReceipt::try_new_authenticated_user(
            owner.user_id.clone(),
            Entity {
                entity_id: membership.team_id.to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole {
                role: membership.role,
            },
        )
        .unwrap(),
    )
    .unwrap()
}

fn create_deals() -> crm_core::pipelines::CreatePipeline {
    crm_core::pipelines::CreatePipeline {
        name: "Imported deals".into(),
        record_type: Some(PipelineRecordType::Company),
        sharing: PipelineSharing::Team,
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pipeline_or_deal_import_by_a_member_who_left_is_a_team_change(pool: PgPool) {
    let Fixture {
        pipelines, access, ..
    } = fixture(&pool).await;
    let team = owner_team(&access).await;
    let pipeline_team = owner_team(&access).await;
    let pipeline_request = request(&access, &viewer(OWNER)).await;
    let deal_request = request(&access, &viewer(OWNER)).await;
    // The owner leaves after their receipt was minted.
    sqlx::query!("DELETE FROM team_user WHERE user_id = $1", OWNER)
        .execute(&pool)
        .await
        .unwrap();

    let pipeline = pipelines
        .import_pipeline(
            &pipeline_team,
            create_deals(),
            pipeline_request,
            vec!["Open".into()],
            Vec::new(),
        )
        .await
        .unwrap_err();
    let deal = pipelines
        .reserve_import_entry(&team, deal_request)
        .await
        .unwrap_err();

    for error in [&pipeline, &deal] {
        assert!(
            matches!(error, PipelineError::Crm(CrmError::ImportTeamChanged)),
            "{error:?}"
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pipeline_or_deal_import_by_a_member_without_crm_access_is_denied(pool: PgPool) {
    let Fixture {
        pipelines, access, ..
    } = fixture(&pool).await;
    let team = owner_team(&access).await;
    let pipeline_team = owner_team(&access).await;
    let pipeline_request = request(&access, &viewer(OWNER)).await;
    let deal_request = request(&access, &viewer(OWNER)).await;
    // Still in the team, without CRM access any more.
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE user_id = $1",
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();

    let pipeline = pipelines
        .import_pipeline(
            &pipeline_team,
            create_deals(),
            pipeline_request,
            vec!["Open".into()],
            Vec::new(),
        )
        .await
        .unwrap_err();
    let deal = pipelines
        .reserve_import_entry(&team, deal_request)
        .await
        .unwrap_err();

    for error in [&pipeline, &deal] {
        assert!(
            matches!(error, PipelineError::Crm(CrmError::AccessDenied)),
            "{error:?}"
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_leaves_while_their_deal_waits_writes_nothing(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let renewal = request(&access, &owner).await;
    // Reserved already: the writer's reservation inserts nothing, and the
    // first wait on its receipt row is inside the deal transaction, under the
    // pipeline's write lock.
    sqlx::query!(
        "INSERT INTO crm_import_requests (team_id, request_id, kind, record_id) VALUES ($1, $2, 'deal_entry', $3)",
        renewal.team_id,
        renewal.id,
        Uuid::now_v7()
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT request_id FROM crm_import_requests WHERE request_id = $1 FOR UPDATE",
        renewal.id
    )
    .fetch_one(&mut *held)
    .await
    .unwrap();
    let holder = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *held)
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);

    let joined = tokio::time::timeout_at(deadline, async {
        tokio::join!(
            workflows.import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal),
            async {
                waited_on(&pool, holder, deadline).await;
                // The member leaves the team meanwhile.
                sqlx::query!("DELETE FROM team_user WHERE user_id = $1", OWNER)
                    .execute(&pool)
                    .await
                    .unwrap();
                held.commit().await.unwrap();
            }
        )
    })
    .await;
    let Ok((left, _)) = joined else {
        panic!("the deal never waited on its receipt before the deadline");
    };

    let left = left.unwrap_err();
    assert!(left.team_changed(), "{left:?}");
    let rows = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_import_requests WHERE request_id = $1 AND made_at IS NOT NULL"#,
        renewal.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 0);
    let entries = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM database_rows AS r
           JOIN crm_pipeline_entities AS p ON p.table_id = r.table_id
           WHERE p.id = $1"#,
        id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(entries, 0);
}

/// The backend `blocked` waits on, until the deadline.
pub(super) async fn backend_blocked_by(
    pool: &PgPool,
    holder: i32,
    deadline: tokio::time::Instant,
) -> i32 {
    while tokio::time::Instant::now() < deadline {
        if let Some(pid) = sqlx::query_scalar!(
            r#"SELECT pid AS "pid!" FROM pg_stat_activity
               WHERE wait_event_type = 'Lock' AND $1 = ANY (pg_blocking_pids(pid))"#,
            holder
        )
        .fetch_optional(pool)
        .await
        .unwrap()
        {
            return pid;
        }
    }
    panic!("no backend waited on backend {holder}'s locks before the deadline");
}

/// Wait until a team deletion waits for `writer` on the team row itself: it
/// holds that row's tuple lock and `writer` blocks it.
pub(super) async fn deletion_waits_on_team_row(
    pool: &PgPool,
    writer: i32,
    deadline: tokio::time::Instant,
) {
    while tokio::time::Instant::now() < deadline {
        let waiting = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM pg_stat_activity a
                   JOIN pg_locks l ON l.pid = a.pid
                   WHERE a.wait_event_type = 'Lock'
                     AND $1 = ANY (pg_blocking_pids(a.pid))
                     AND l.locktype = 'tuple' AND l.relation = 'team'::regclass
                     AND l.granted
               ) AS "waiting!""#,
            writer
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting {
            return;
        }
    }
    panic!("no deletion waited for backend {writer} on the team row before the deadline");
}

/// Delete `team` once `start` is notified, committing it.
pub(super) async fn delete_team_when(
    pool: &PgPool,
    team: Uuid,
    start: &tokio::sync::Notify,
) -> Result<(), String> {
    start.notified().await;
    let mut deleting = pool.begin().await.unwrap();
    sqlx::query!("DELETE FROM team WHERE id = $1", team)
        .execute(&mut *deleting)
        .await
        .map_err(|error| error.to_string())?;
    deleting.commit().await.map_err(|error| error.to_string())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deal_written_before_its_team_is_deleted_is_made_and_the_deletion_waits(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let renewal = request(&access, &owner).await;
    sqlx::query!(
        "INSERT INTO crm_import_requests (team_id, request_id, kind, record_id) VALUES ($1, $2, 'deal_entry', $3)",
        renewal.team_id,
        renewal.id,
        Uuid::now_v7()
    )
    .execute(&pool)
    .await
    .unwrap();
    // The writer, holding the team row, waits on its receipt.
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT request_id FROM crm_import_requests WHERE request_id = $1 FOR UPDATE",
        renewal.id
    )
    .fetch_one(&mut *held)
    .await
    .unwrap();
    let holder = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *held)
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let start_delete = tokio::sync::Notify::new();

    let joined = tokio::time::timeout_at(deadline, async {
        tokio::join!(
            workflows.import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal),
            delete_team_when(&pool, renewal.team_id, &start_delete),
            async {
                let writer = backend_blocked_by(&pool, holder, deadline).await;
                start_delete.notify_one();
                deletion_waits_on_team_row(&pool, writer, deadline).await;
                held.commit().await.unwrap();
            }
        )
    })
    .await;
    let Ok((written, deleted, _)) = joined else {
        panic!("the barrier timed out");
    };

    // The deal commits first; the deletion then takes it with the team.
    assert!(
        matches!(
            written,
            Ok(ImportedEntry::Live {
                replayed: false,
                ..
            })
        ),
        "{written:?}"
    );
    deleted.unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deal_written_after_its_team_is_deleted_is_a_team_change(pool: PgPool) {
    let Fixture {
        workflows,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let (pipeline, _) = live(
        workflows
            .import_pipeline(&owner, deals(), request(&access, &owner).await)
            .await
            .unwrap(),
    );
    let id = pipeline.pipeline.pipeline.id;
    let renewal = request(&access, &owner).await;
    // The deletion holds the team row, uncommitted, while the deal reserves
    // its request: the receipt's team key waits for it.
    let mut deleting = pool.begin().await.unwrap();
    sqlx::query!("DELETE FROM team WHERE id = $1", renewal.team_id)
        .execute(&mut *deleting)
        .await
        .unwrap();
    let deleter = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *deleting)
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);

    let joined = tokio::time::timeout_at(deadline, async {
        tokio::join!(
            workflows.import_entry(&owner, id, deal(acme, "https://crm.example.com/1"), renewal),
            async {
                backend_blocked_by(&pool, deleter, deadline).await;
                deleting.commit().await.unwrap();
            }
        )
    })
    .await;
    let Ok((written, _)) = joined else {
        panic!("the barrier timed out");
    };

    let error = written.unwrap_err();
    assert!(error.team_changed(), "{error:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pipeline_whose_team_is_deleted_before_it_is_provisioned_is_a_team_change(pool: PgPool) {
    let Fixture {
        workflows, access, ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let requested = request(&access, &owner).await;
    // Provisioning is held at the team-share guard, after the request is
    // reserved; team deletion takes the same guard before its delete.
    let mut held = pool.begin().await.unwrap();
    sqlx::query!("SELECT pg_advisory_xact_lock(1413824845, 1)")
        .execute(&mut *held)
        .await
        .unwrap();
    let holder = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *held)
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);

    let joined = tokio::time::timeout_at(deadline, async {
        tokio::join!(
            workflows.import_pipeline(&owner, deals(), requested),
            async {
                backend_blocked_by(&pool, holder, deadline).await;
                sqlx::query!("DELETE FROM team WHERE id = $1", requested.team_id)
                    .execute(&mut *held)
                    .await
                    .unwrap();
                held.commit().await.unwrap();
            }
        )
    })
    .await;
    let Ok((imported, _)) = joined else {
        panic!("the barrier timed out");
    };

    let error = imported.unwrap_err();
    assert!(error.team_changed(), "{error:?}");
}

/// The receipt a fresh pipeline import rereads when its pipeline comes back
/// unavailable: present for a pipeline removed in a live team, even once the
/// member lost CRM access (the import's view stays `Unavailable`, never a
/// second membership refusal); gone with a deleted team.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_made_pipelines_receipt_outlives_its_pipeline_but_not_its_team(pool: PgPool) {
    let Fixture {
        pipelines, access, ..
    } = fixture(&pool).await;
    let team = owner_team(&access).await;
    let requested = request(&access, &viewer(OWNER)).await;
    let made = pipelines
        .import_pipeline(
            &team,
            create_deals(),
            requested,
            vec!["Open".into()],
            Vec::new(),
        )
        .await
        .unwrap();
    let crm_core::pipelines::ImportedPipeline::Live { pipeline, .. } = made else {
        panic!("the pipeline was not made");
    };
    sqlx::query!(
        "DELETE FROM crm_pipeline_entities WHERE id = $1",
        pipeline.pipeline.id
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE user_id = $1",
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();

    let removed = pipelines
        .reread_import_pipeline(&team, requested)
        .await
        .unwrap();
    // The full lookup would refuse instead: it checks membership again.
    let looked_up = pipelines.imported_pipeline(&team, requested).await;

    assert!(removed.is_some_and(|receipt| receipt.made), "{removed:?}");
    assert!(
        matches!(looked_up, Err(PipelineError::Crm(CrmError::AccessDenied))),
        "{looked_up:?}"
    );

    sqlx::query!("DELETE FROM team WHERE id = $1", requested.team_id)
        .execute(&pool)
        .await
        .unwrap();
    let gone = pipelines
        .reread_import_pipeline(&team, requested)
        .await
        .unwrap();
    assert!(gone.is_none(), "{gone:?}");
}

//! A reviewed plan is written into the team it was staged for, never the
//! one its user is in when the write starts.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_moved_after_review_has_every_object_refused_and_nothing_claimed(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-moved-owner", team).await;
    let elsewhere = Uuid::now_v7();
    teammate(&pool, "hubspot-moved-elsewhere", elsewhere).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-moved-owner@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    // The owner moves to another team between the review and the write.
    sqlx::query!(
        "UPDATE team_user SET team_id = $1 WHERE user_id = $2",
        elsewhere,
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    // Any team claim the write tried to take fails loudly instead, and the
    // failure would stay on the row in place of the typed refusal.
    sqlx::query!(
        "CREATE FUNCTION refuse_claim() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             RAISE EXCEPTION 'a team claim was taken';
         END $$"
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "CREATE TRIGGER refuse_claim BEFORE UPDATE OF team_id ON import_entity
         FOR EACH ROW WHEN (NEW.team_id IS NOT NULL) EXECUTE FUNCTION refuse_claim()"
    )
    .execute(&pool)
    .await
    .unwrap();

    let report = finish(planned, &owner, NotionWriteChoices::default()).await;

    let rows = PgImportRepo::new(pool.clone())
        .list(&owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap();
    let written: Vec<_> = rows
        .iter()
        .filter(|row| row.status != ImportStatus::Discarded)
        .collect();
    assert!(!written.is_empty());
    for row in written {
        assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
        assert_eq!(row.team_id, None, "nothing is claimed: {row:?}");
        assert_eq!(
            row.last_error.as_deref(),
            Some(ImportError::CrmTeamChanged.to_string().as_str())
        );
    }
    assert!(crm.pipelines.lock().unwrap().is_empty());
    assert!(crm.companies.lock().unwrap().is_empty());
    assert!(crm.contacts.lock().unwrap().is_empty());
    assert!(crm.entries.lock().unwrap().is_empty());
    assert!(!report.failures.is_empty(), "{report:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_superseded_write_never_refuses_its_successors_rows(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-superseded-owner", team).await;
    let elsewhere = Uuid::now_v7();
    teammate(&pool, "hubspot-superseded-elsewhere", elsewhere).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-superseded-owner@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    // A write takes the run and its rows, then stalls...
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    repo.transition_run(
        &owner,
        ImportSource::Hubspot,
        &[RunStatus::Ready],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    let earlier = repo
        .take_run(
            &owner,
            Uuid::now_v7(),
            LEASE,
            &NotionJob::Write {
                review_id: planned.review,
            },
            None,
        )
        .await
        .unwrap()
        .unwrap();
    let rows: Vec<Uuid> = repo
        .list(&owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap()
        .into_iter()
        .filter(|row| row.status == ImportStatus::Staged)
        .map(|row| row.id)
        .collect();
    repo.claim_importing(&owner, &rows, &rows, Some(team))
        .await
        .unwrap();
    // ...its lease runs out and another process adopts the run, while the
    // owner is in another team.
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - INTERVAL '1 minute' WHERE user_id = $1",
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    let adopted = repo
        .adopt_stalled_runs(Some(&owner), Uuid::now_v7(), LEASE, LEASE, 1)
        .await
        .unwrap();
    assert_eq!(adopted.len(), 1);
    sqlx::query!(
        "UPDATE team_user SET team_id = $1 WHERE user_id = $2",
        elsewhere,
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();

    // The stalled write wakes and reads the team change.
    let control = JobControl::new(CancellationToken::new(), earlier);
    planned
        .service
        .scoped(ImportSource::Hubspot)
        .write_hubspot(&owner, planned.review, &control)
        .await
        .unwrap();

    assert!(control.handed_over(), "it stops as having lost its lease");
    let refused = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM import_entity
           WHERE user_id = $1 AND source = 'hubspot' AND last_error IS NOT NULL"#,
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(refused, 0, "the adopter's rows are left alone");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_moved_members_row_held_past_its_bound_leaves_the_others_refused(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-moved-busy", team).await;
    let elsewhere = Uuid::now_v7();
    teammate(&pool, "hubspot-moved-busy-elsewhere", elsewhere).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-moved-busy@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    repo.transition_run(
        &owner,
        ImportSource::Hubspot,
        &[RunStatus::Ready],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    let lease = repo
        .take_run(
            &owner,
            Uuid::now_v7(),
            LEASE,
            &NotionJob::Write {
                review_id: planned.review,
            },
            None,
        )
        .await
        .unwrap()
        .unwrap();
    let rows: Vec<Uuid> = repo
        .list(&owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap()
        .into_iter()
        .filter(|row| row.status == ImportStatus::Staged)
        .map(|row| row.id)
        .collect();
    repo.claim_importing(&owner, &rows, &rows, None)
        .await
        .unwrap();
    // The owner moves to another team between the review and the write...
    sqlx::query!(
        "UPDATE team_user SET team_id = $1 WHERE user_id = $2",
        elsewhere,
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    // ...and another statement holds the first row the write refuses (the
    // ledger's own order) and does not let go.
    let first = repo
        .list(&owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap()
        .into_iter()
        .find(|row| row.status == ImportStatus::Importing)
        .unwrap()
        .id;
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
        first
    )
    .fetch_one(&mut *blocker)
    .await
    .unwrap();

    let written = planned
        .service
        .scoped(ImportSource::Hubspot)
        .write_hubspot(
            &owner,
            planned.review,
            &JobControl::new(CancellationToken::new(), lease),
        )
        .await;
    blocker.rollback().await.unwrap();

    assert!(written.is_ok(), "{written:?}");
    let refused = ImportError::CrmTeamChanged.to_string();
    for id in rows {
        let row = repo.get(&owner, id).await.unwrap().unwrap();
        if id == first {
            assert_eq!(row.status, ImportStatus::Importing, "left for a retry");
        } else {
            assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
            assert_eq!(row.last_error.as_deref(), Some(refused.as_str()));
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_staged_with_no_team_is_refused_and_never_claimed(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-no-team", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-no-team@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    // A build from before team-bound plans staged this row: it names no
    // team. A team claim on it fails loudly instead of the typed refusal.
    let acme = row_id(&pool, &owner, "company:10").await;
    sqlx::query!(
        "UPDATE import_entity SET metadata = metadata - 'team' WHERE id = $1",
        acme
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "CREATE FUNCTION refuse_claim() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             RAISE EXCEPTION 'a team claim was taken';
         END $$"
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(&format!(
        "CREATE TRIGGER refuse_claim BEFORE UPDATE OF team_id ON import_entity
         FOR EACH ROW WHEN (NEW.team_id IS NOT NULL AND NEW.id = '{acme}') EXECUTE FUNCTION refuse_claim()"
    ))
    .execute(&pool)
    .await
    .unwrap();

    let report = finish(planned, &owner, NotionWriteChoices::default()).await;

    let row = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .get(&owner, acme)
        .await
        .unwrap()
        .unwrap();
    let reason = ImportError::CrmPlannedBeforeUpgrade.to_string();
    assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    assert_eq!(row.team_id, None, "nothing is claimed: {row:?}");
    assert_eq!(row.last_error.as_deref(), Some(reason.as_str()));
    assert!(
        report
            .failures
            .iter()
            .any(|failure| failure.import_id == acme
                && failure.reason.as_deref() == Some(reason.as_str())),
        "{:?}",
        report.failures
    );
    // Its company is never made; the rows that name their team still are.
    let companies = crm.companies.lock().unwrap().clone();
    assert!(
        companies.iter().all(|(_, name, _)| name != "Acme"),
        "{companies:?}"
    );
    assert_eq!(crm.pipelines.lock().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_approval_refuses_a_row_staged_with_no_team_before_anything_writes(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-approved-no-team", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-approved-no-team@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    // A build from before team-bound plans staged this row: it names no team.
    let acme = row_id(&pool, &owner, "company:10").await;
    sqlx::query("UPDATE import_entity SET metadata = metadata - 'team' WHERE id = $1")
        .bind(acme)
        .execute(&pool)
        .await
        .unwrap();
    // Every row the approval moves to importing is logged, and the take that
    // follows the approval misses, so the process stops right after the
    // approval commits: nothing writes, and nothing adopts.
    sqlx::query("CREATE TABLE went_importing (id uuid NOT NULL)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "CREATE FUNCTION log_importing() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             INSERT INTO went_importing VALUES (NEW.id);
             RETURN NEW;
         END $$",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER log_importing AFTER UPDATE OF status ON import_entity
         FOR EACH ROW WHEN (NEW.status = 'importing') EXECUTE FUNCTION log_importing()",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE FUNCTION miss_take() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             RETURN NULL;
         END $$",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER miss_take BEFORE UPDATE ON import_run
         FOR EACH ROW WHEN (OLD.lease_owner IS NULL AND NEW.lease_owner IS NOT NULL)
         EXECUTE FUNCTION miss_take()",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Every other row the review copies names its team and is approved.
    let mut approved: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM import_entity WHERE review_id = $1 AND status = 'staged' AND id <> $2
           AND metadata->'plan'->>'decision' = 'copy'",
    )
    .bind(planned.review)
    .bind(acme)
    .fetch_all(&pool)
    .await
    .unwrap();
    approved.sort();
    assert!(!approved.is_empty());

    let started = planned
        .service
        .start_workspace_write(
            &owner,
            ImportSource::Hubspot,
            planned.review,
            NotionWriteChoices::default(),
        )
        .await;

    assert!(
        matches!(started, Err(ImportError::NotReady(_))),
        "{started:?}"
    );
    let reason = ImportError::CrmPlannedBeforeUpgrade.to_string();
    let rows = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .list(&owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap();
    let mut went_importing: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM went_importing")
        .fetch_all(&pool)
        .await
        .unwrap();
    went_importing.sort();
    assert_eq!(went_importing, approved);
    let refused = rows.iter().find(|row| row.id == acme).unwrap();
    assert_eq!(refused.status, ImportStatus::Staged, "{refused:?}");
    assert_eq!(refused.last_error.as_deref(), Some(reason.as_str()));
    let mut importing: Vec<Uuid> = rows
        .iter()
        .filter(|row| row.status == ImportStatus::Importing)
        .map(|row| row.id)
        .collect();
    importing.sort();
    assert_eq!(importing, approved);
    assert!(crm.companies.lock().unwrap().is_empty());
}

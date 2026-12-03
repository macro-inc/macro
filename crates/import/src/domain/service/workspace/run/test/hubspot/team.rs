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

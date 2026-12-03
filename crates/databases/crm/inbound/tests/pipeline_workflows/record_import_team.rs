//! An import's natural-key lookups are bound to the team it is written for:
//! a user who moved to another team between the receipt lookup and the
//! natural-key lookup gets a team change, never the other team's record.

use super::*;
use {crm_core::import_requests::ImportRecordKind, crm_core::import_requests::ImportRequest};
use {crm_core::record_import::CrmRecordImports, crm_core::record_import::Requested};

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_natural_key_lookup_after_a_team_move_is_a_team_change(pool: PgPool) {
    let Fixture {
        pipelines,
        crm,
        access,
        ..
    } = fixture(&pool).await;
    let imports = CrmRecordImports::new(
        crm.clone(),
        access.clone(),
        Arc::new(Workflows::new(pipelines, crm, access.clone())),
    );
    let owner = viewer(OWNER);
    let planned = access
        .get_user_team(&owner.user_id)
        .await
        .unwrap()
        .unwrap()
        .team_id;
    // Another team whose CRM holds the same domain and address.
    let elsewhere = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Elsewhere', $2)",
        elsewhere,
        MEMBER
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_crm_settings (team_id, crm_enabled) VALUES ($1, true)",
        elsewhere
    )
    .execute(&pool)
    .await
    .unwrap();
    let theirs = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, custom_name, first_interaction, last_interaction)
         VALUES ($1, $2, 'Moved Co', now(), now())",
        theirs,
        elsewhere
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, 'moved.example.com')",
        theirs,
        elsewhere
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, company_id, email, name, first_interaction, last_interaction)
         VALUES ($1, $2, 'kim@moved.example.com', 'Kim Park', now(), now())",
        Uuid::now_v7(),
        theirs
    )
    .execute(&pool)
    .await
    .unwrap();
    // The write asks what its request made, in the team it was planned
    // for...
    let request = ImportRequest {
        team_id: planned,
        id: Uuid::now_v7(),
    };
    assert_eq!(
        imports
            .requested(&owner, ImportRecordKind::Company, request, None)
            .await
            .unwrap(),
        Requested::Fresh
    );
    // ...then the user moves to the other team before its natural-key
    // lookups.
    sqlx::query!(
        "UPDATE team_user SET team_id = $1 WHERE user_id = $2",
        elsewhere,
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();

    let company = imports
        .company_by_domain(&owner, planned, "moved.example.com")
        .await;
    let contact = imports
        .contact_by_email(&owner, planned, "kim@moved.example.com")
        .await;

    let company = company.unwrap_err();
    assert!(company.team_changed(), "{company:?}");
    let contact = contact.unwrap_err();
    assert!(contact.team_changed(), "{contact:?}");
}

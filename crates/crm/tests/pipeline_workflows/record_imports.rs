//! Another CRM's imports of companies and contacts: a request's record is
//! found again as it is now, never made a second time.

use super::*;
use crm::domain::import_requests::ImportRecordKind;
use crm::domain::{
    import_requests::ImportRequest,
    record_import::{CrmRecordImports, Imported, Requested},
    service::{CrmService, ImportContactParent},
};

type Imports = CrmRecordImports<Crm, Access, Workflows>;

struct Setup {
    imports: Imports,
    crm: Arc<Crm>,
    access: Arc<Access>,
    acme: Uuid,
    globex: Uuid,
    team_id: Uuid,
}

async fn setup(pool: &PgPool) -> Setup {
    let Fixture {
        pipelines,
        crm,
        access,
        acme,
        globex,
        ..
    } = fixture(pool).await;
    let team_id = access
        .get_user_team(&viewer(OWNER).user_id)
        .await
        .unwrap()
        .unwrap()
        .team_id;
    let imports = CrmRecordImports::new(
        crm.clone(),
        access.clone(),
        Arc::new(Workflows::new(pipelines, crm.clone(), access.clone())),
    );
    Setup {
        imports,
        crm,
        access,
        acme,
        globex,
        team_id,
    }
}

fn request(team_id: Uuid) -> ImportRequest {
    ImportRequest {
        team_id,
        id: Uuid::now_v7(),
    }
}

async fn team_receipt(access: &Access, viewer: &Viewer) -> CrmTeamReceipt<MemberTeamRole> {
    let membership = access
        .get_user_team(&viewer.user_id)
        .await
        .unwrap()
        .unwrap();
    CrmTeamReceipt::from_team_receipt(
        EntityAccessReceipt::try_new_authenticated_user(
            viewer.user_id.clone(),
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

fn record(imported: Imported) -> Uuid {
    match imported {
        Imported::Record(id) => id,
        Imported::Unavailable => panic!("the record is unavailable"),
    }
}

/// Merge company `retired` into `survivor`, as CRM's merge leaves them.
async fn merge_company(pool: &PgPool, retired: Uuid, survivor: Uuid) {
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

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_company_merged_away_after_its_import_replays_as_its_survivor(pool: PgPool) {
    let Setup {
        imports,
        acme,
        team_id,
        ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let request = request(team_id);
    let made = record(
        imports
            .create_company(&owner, "Imported Co", Some("imported.example.com"), request)
            .await
            .unwrap(),
    );
    merge_company(&pool, made, acme).await;

    let again = imports
        .create_company(&owner, "Imported Co", Some("imported.example.com"), request)
        .await
        .unwrap();
    let teammates = imports
        .create_company(
            &viewer(MEMBER),
            "Imported Co",
            Some("imported.example.com"),
            request,
        )
        .await
        .unwrap();

    assert_eq!(again, Imported::Record(acme));
    assert_eq!(teammates, Imported::Record(acme));
    assert_eq!(
        imports
            .requested(&owner, ImportRecordKind::Company, request, None)
            .await
            .unwrap(),
        Requested::Made(acme)
    );
    let made_again = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_domains WHERE domain = 'imported.example.com'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(made_again, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_imported_company_is_unavailable_not_made_again(pool: PgPool) {
    let Setup {
        imports, team_id, ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let request = request(team_id);
    let made = record(
        imports
            .create_company(&owner, "Imported Co", Some("imported.example.com"), request)
            .await
            .unwrap(),
    );
    sqlx::query!("DELETE FROM crm_companies WHERE id = $1", made)
        .execute(&pool)
        .await
        .unwrap();

    let again = imports
        .create_company(&owner, "Imported Co", Some("imported.example.com"), request)
        .await
        .unwrap();

    assert_eq!(again, Imported::Unavailable);
    assert_eq!(
        imports
            .requested(&owner, ImportRecordKind::Company, request, None)
            .await
            .unwrap(),
        Requested::Unavailable
    );
    let companies = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_companies WHERE custom_name = 'Imported Co'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(companies, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_stopped_before_its_further_addresses_is_finished_by_the_next_call(pool: PgPool) {
    let Setup {
        imports,
        crm,
        access,
        team_id,
        ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let request = request(team_id);
    let emails: Vec<String> = vec![
        "pat@imported.example.com".into(),
        "pat.work@imported.example.com".into(),
        "pat.home@imported.example.com".into(),
    ];
    // A first call made the contact with its primary address, then stopped
    // before adding the others.
    let team = team_receipt(&access, &owner).await;
    crm.import_contact(
        ImportContactParent::Team(&team),
        request,
        "Pat Doe",
        Some(&emails[0]),
        false,
    )
    .await
    .unwrap();
    let Requested::Unfinished(made) = imports
        .requested(&owner, ImportRecordKind::Contact, request, None)
        .await
        .unwrap()
    else {
        panic!("the contact is unfinished");
    };

    let again = imports
        .create_contact(&owner, "Pat Doe", &emails, None, request)
        .await
        .unwrap();

    assert_eq!(again, Imported::Record(made));
    for email in &emails {
        assert_eq!(
            imports.contact_by_email(&owner, email).await.unwrap(),
            Some(made),
            "{email}"
        );
    }
    assert_eq!(
        imports
            .requested(&owner, ImportRecordKind::Contact, request, None)
            .await
            .unwrap(),
        Requested::Made(made)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_import_request_planned_for_another_team_is_refused(pool: PgPool) {
    let Setup { imports, .. } = setup(&pool).await;
    let owner = viewer(OWNER);
    let elsewhere = request(Uuid::now_v7());

    let refused = imports
        .create_company(
            &owner,
            "Imported Co",
            Some("imported.example.com"),
            elsewhere,
        )
        .await;

    assert!(refused.is_err());
    let companies = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_companies WHERE custom_name = 'Imported Co'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(companies, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_moved_to_another_company_after_its_import_replays_as_itself(pool: PgPool) {
    let Setup {
        imports,
        acme,
        globex,
        team_id,
        ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let request = request(team_id);
    // An address-less contact filed under Acme, then moved to Globex before
    // the import recorded it.
    let made = record(
        imports
            .create_contact(&owner, "Pat Doe", &[], Some(acme), request)
            .await
            .unwrap(),
    );
    sqlx::query!(
        "UPDATE crm_contacts SET company_id = $1 WHERE id = $2",
        globex,
        made
    )
    .execute(&pool)
    .await
    .unwrap();

    let again = imports
        .create_contact(&owner, "Pat Doe", &[], Some(acme), request)
        .await
        .unwrap();

    assert_eq!(again, Imported::Record(made));
    let filed = sqlx::query_scalar!("SELECT company_id FROM crm_contacts WHERE id = $1", made)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(filed, Some(globex));
}

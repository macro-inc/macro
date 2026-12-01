//! Another CRM's imports of companies and contacts: a request's record is
//! found again as it is now, never made a second time.

use super::*;
use crm::domain::import_requests::ImportRecordKind;
use crm::domain::{
    import_requests::ImportRequest,
    model::CrmError,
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
async fn an_import_request_planned_for_another_team_is_refused_as_a_team_change(pool: PgPool) {
    let Setup {
        imports,
        crm,
        access,
        acme,
        ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    // The import was planned while the user was in another team.
    let elsewhere = request(Uuid::now_v7());

    let company = imports
        .create_company(
            &owner,
            "Imported Co",
            Some("imported.example.com"),
            elsewhere,
        )
        .await
        .unwrap_err();
    let team_contact = imports
        .create_contact(
            &owner,
            "Pat Doe",
            &["pat@imported.example.com".into()],
            None,
            elsewhere,
        )
        .await
        .unwrap_err();
    let filed_contact = imports
        .create_contact(&owner, "Pat Doe", &[], Some(acme), elsewhere)
        .await
        .unwrap_err();
    let pipeline = imports
        .create_deal_pipeline(&owner, "Imported deals", &["Open".into()], elsewhere)
        .await
        .unwrap_err();
    let looked_up = imports
        .requested(&owner, ImportRecordKind::Contact, elsewhere, None)
        .await
        .unwrap_err();
    // The CRM service refuses it too, given the current team's receipt.
    let team = team_receipt(&access, &owner).await;
    let direct = crm
        .import_contact(
            ImportContactParent::Team(&team),
            elsewhere,
            "Pat Doe",
            None,
            true,
        )
        .await
        .unwrap_err();

    for error in [
        &company,
        &team_contact,
        &filed_contact,
        &pipeline,
        &looked_up,
    ] {
        assert!(error.team_changed(), "{error:?}");
    }
    assert!(matches!(direct, CrmError::ImportTeamChanged), "{direct:?}");
    let receipts = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM crm_import_requests"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(receipts, 0);
    let contacts =
        sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM crm_contacts WHERE name = 'Pat Doe'"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(contacts, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unfinished_contact_moved_away_from_a_deleted_company_is_finished_by_its_id(
    pool: PgPool,
) {
    let Setup {
        imports,
        globex,
        team_id,
        ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let origin = record(
        imports
            .create_company(
                &owner,
                "Origin",
                Some("origin.example.com"),
                request(team_id),
            )
            .await
            .unwrap(),
    );
    let request = request(team_id);
    let emails: Vec<String> = vec![
        "pat@origin.example.com".into(),
        "pat.home@example.net".into(),
    ];
    // A first call made the contact under Origin, then stopped before it
    // finished; the user then moved it to Globex and deleted Origin.
    fail_completion(&pool).await;
    imports
        .create_contact(&owner, "Pat Doe", &emails, Some(origin), request)
        .await
        .unwrap_err();
    sqlx::query("DROP TRIGGER fail_completion ON crm_import_requests")
        .execute(&pool)
        .await
        .unwrap();
    let Requested::Unfinished(made) = imports
        .requested(&owner, ImportRecordKind::Contact, request, None)
        .await
        .unwrap()
    else {
        panic!("the contact is unfinished");
    };
    sqlx::query!(
        "UPDATE crm_contacts SET company_id = $1 WHERE id = $2",
        globex,
        made
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!("DELETE FROM crm_companies WHERE id = $1", origin)
        .execute(&pool)
        .await
        .unwrap();

    let again = imports
        .create_contact(&owner, "Pat Doe", &emails, Some(origin), request)
        .await
        .unwrap();

    assert_eq!(again, Imported::Record(made));
    assert_eq!(
        imports.contact_by_email(&owner, &emails[1]).await.unwrap(),
        Some(made)
    );
    assert_eq!(
        imports
            .requested(&owner, ImportRecordKind::Contact, request, None)
            .await
            .unwrap(),
        Requested::Made(made)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unfinished_contact_replanned_without_addresses_is_finished(pool: PgPool) {
    let Setup {
        imports,
        crm,
        access,
        team_id,
        ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let request = request(team_id);
    let team = team_receipt(&access, &owner).await;
    crm.import_contact(
        ImportContactParent::Team(&team),
        request,
        "Pat Doe",
        Some("pat@imported.example.com"),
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

    // The source has no addresses for it any more.
    let again = imports
        .create_contact(&owner, "Pat Doe", &[], None, request)
        .await
        .unwrap();

    assert_eq!(again, Imported::Record(made));
    assert_eq!(
        imports
            .requested(&owner, ImportRecordKind::Contact, request, None)
            .await
            .unwrap(),
        Requested::Made(made)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_stopped_after_one_further_address_gets_the_rest(pool: PgPool) {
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
    let team = team_receipt(&access, &owner).await;
    let Imported::Record(made) = crm
        .import_contact(
            ImportContactParent::Team(&team),
            request,
            "Pat Doe",
            Some(&emails[0]),
            false,
        )
        .await
        .map(Imported::from)
        .unwrap()
    else {
        panic!("the contact was made");
    };
    // The first call added one further address, then stopped.
    sqlx::query!(
        "INSERT INTO crm_contact_emails (contact_id, email) VALUES ($1, $2)",
        made,
        emails[1]
    )
    .execute(&pool)
    .await
    .unwrap();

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
async fn a_hidden_imported_company_is_unavailable_to_a_member_who_cannot_see_it(pool: PgPool) {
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
    sqlx::query!("UPDATE crm_companies SET hidden = true WHERE id = $1", made)
        .execute(&pool)
        .await
        .unwrap();

    let again = imports
        .create_company(
            &viewer(MEMBER),
            "Imported Co",
            Some("imported.example.com"),
            request,
        )
        .await
        .unwrap();
    let looked_up = imports
        .requested(&viewer(MEMBER), ImportRecordKind::Company, request, None)
        .await
        .unwrap();

    assert_eq!(again, Imported::Unavailable);
    assert_eq!(looked_up, Requested::Unavailable);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pipeline_replay_is_not_refused_for_stages_it_would_not_take_now(pool: PgPool) {
    let Setup {
        imports, team_id, ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let request = request(team_id);
    let made = record(
        imports
            .create_deal_pipeline(&owner, "Imported deals", &["Open".into()], request)
            .await
            .unwrap(),
    );

    // The source's stages changed into ones a new pipeline would refuse.
    let again = imports
        .create_deal_pipeline(
            &owner,
            "Imported deals",
            &["Open".into(), "Open".into(), "x".repeat(500)],
            request,
        )
        .await
        .unwrap();

    assert_eq!(again, Imported::Record(made));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_interactive_create_and_an_import_with_the_same_token_make_different_records(
    pool: PgPool,
) {
    let Setup {
        imports,
        crm,
        access,
        team_id,
        ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let token = Uuid::now_v7();
    let team = team_receipt(&access, &owner).await;

    let interactive = crm
        .create_company_with_request_id(&team, "Typed in", None, Some(token))
        .await
        .unwrap()
        .company
        .id;
    let imported = record(
        imports
            .create_company(
                &owner,
                "Imported",
                None,
                ImportRequest { team_id, id: token },
            )
            .await
            .unwrap(),
    );

    assert_ne!(interactive, imported);
    let reserved = sqlx::query_scalar!(
        "SELECT record_id FROM crm_import_requests WHERE request_id = $1",
        token
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reserved, imported);
    assert_eq!(reserved.get_version_num(), 7);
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

/// Fails finishing every contact receipt, as a stop before the finish would.
async fn fail_completion(pool: &PgPool) {
    sqlx::query(
        "CREATE FUNCTION fail_completion() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             IF NEW.completed_at IS NOT NULL AND OLD.completed_at IS NULL AND OLD.made_at IS NOT NULL THEN
                 RAISE EXCEPTION 'stopped before finishing';
             END IF;
             RETURN NEW;
         END $$",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER fail_completion BEFORE UPDATE ON crm_import_requests
         FOR EACH ROW EXECUTE FUNCTION fail_completion()",
    )
    .execute(pool)
    .await
    .unwrap();
}

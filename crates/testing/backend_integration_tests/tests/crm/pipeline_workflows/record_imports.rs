//! Another CRM's imports of companies and contacts: a request's record is
//! found again as it is now, never made a second time.

use super::*;
use crm_core::crm_transfer::TransferError;
use crm_core::import_requests::ImportRecordKind;
use {
    crm_core::import_requests::ImportRequest, crm_core::model::CrmError,
    crm_core::record_import::CrmRecordImports, crm_core::record_import::Imported,
    crm_core::record_import::Requested, crm_core::service::CrmService,
    crm_core::service::ImportContactParent,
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
    imported.record().expect("the record is unavailable")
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

    assert_eq!(again, Imported::Replayed(acme));
    assert_eq!(teammates, Imported::Replayed(acme));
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

    assert_eq!(again, Imported::Resumed(made));
    for email in &emails {
        assert_eq!(
            imports
                .contact_by_email(&owner, team_id, email)
                .await
                .unwrap(),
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
    sqlx::query!("DROP TRIGGER fail_completion ON crm_import_requests")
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

    assert_eq!(again, Imported::Resumed(made));
    assert_eq!(
        imports
            .contact_by_email(&owner, team_id, &emails[1])
            .await
            .unwrap(),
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

    assert_eq!(again, Imported::Resumed(made));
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
    let Imported::Created(made) = crm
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

    assert_eq!(again, Imported::Resumed(made));
    for email in &emails {
        assert_eq!(
            imports
                .contact_by_email(&owner, team_id, email)
                .await
                .unwrap(),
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

    assert_eq!(again, Imported::Replayed(made));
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
        .create_company_with_request_id(
            &team,
            crm_core::service::NewCompany {
                name: "Typed in",
                domain: None,
                visibility: crm_core::record_visibility::RecordVisibility::Team,
            },
            Some(token),
        )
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

    assert_eq!(again, Imported::Replayed(made));
    let filed = sqlx::query_scalar!("SELECT company_id FROM crm_contacts WHERE id = $1", made)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(filed, Some(globex));
}

/// Fails finishing every contact receipt, as a stop before the finish would.
async fn fail_completion(pool: &PgPool) {
    sqlx::query!(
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
    sqlx::query!(
        "CREATE TRIGGER fail_completion BEFORE UPDATE ON crm_import_requests
         FOR EACH ROW EXECUTE FUNCTION fail_completion()",
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Notifies `import_reserved` with the record id of every fresh reservation,
/// once it commits: the moment a writer has read its unmade receipt.
async fn notify_reservations(pool: &PgPool) -> sqlx::postgres::PgListener {
    sqlx::query!(
        "CREATE FUNCTION notify_reserved() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             PERFORM pg_notify('import_reserved', NEW.record_id::text);
             RETURN NEW;
         END $$",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "CREATE TRIGGER notify_reserved AFTER INSERT ON crm_import_requests
         FOR EACH ROW EXECUTE FUNCTION notify_reserved()",
    )
    .execute(pool)
    .await
    .unwrap();
    let mut listener = sqlx::postgres::PgListener::connect_with(pool)
        .await
        .unwrap();
    listener.listen("import_reserved").await.unwrap();
    listener
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stale_company_writer_replays_instead_of_taking_a_new_holder_of_its_domain(pool: PgPool) {
    let Setup {
        imports, team_id, ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let request = request(team_id);
    let mut reserved = notify_reservations(&pool).await;
    // Writer B is held at the domain lock, which it takes after reading its
    // still unmade reservation.
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
        format!("{team_id}:imported.example.com")
    )
    .execute(&mut *held)
    .await
    .unwrap();

    // A writer that fails before reserving must not hang the barrier: at the
    // deadline the writer and the held transaction are dropped, naming the
    // stage.
    let stage = std::sync::Mutex::new("waiting for the reservation");
    let joined = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        tokio::join!(
        imports.create_company(&owner, "Imported Co", Some("imported.example.com"), request),
        async {
            let record: Uuid = reserved.recv().await.unwrap().payload().parse().unwrap();
            *stage.lock().unwrap() = "making the record as the other writer";
            // Meanwhile writer A made the company, then the user deleted it
            // and gave its domain to another company.
            sqlx::query!(
                "UPDATE crm_import_requests SET made_at = now(), completed_at = now() WHERE record_id = $1",
                record
            )
            .execute(&mut *held)
            .await
            .unwrap();
            let other = Uuid::now_v7();
            sqlx::query!(
                "INSERT INTO crm_companies (id, team_id, custom_name, first_interaction, last_interaction)
                 VALUES ($1, $2, 'Other', now(), now())",
                other,
                team_id
            )
            .execute(&mut *held)
            .await
            .unwrap();
            sqlx::query!(
                "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, 'imported.example.com')",
                other,
                team_id
            )
            .execute(&mut *held)
            .await
            .unwrap();
            held.commit().await.unwrap();
            *stage.lock().unwrap() = "waiting for the writer to finish";
        }
        )
    })
    .await;
    let Ok((stale, _)) = joined else {
        panic!("the barrier timed out {}", stage.lock().unwrap());
    };

    // The request's company is gone; the domain's new holder is not it.
    assert_eq!(stale.unwrap(), Imported::Unavailable);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stale_contact_writer_replays_a_contact_moved_from_its_deleted_company(pool: PgPool) {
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
    let mut reserved = notify_reservations(&pool).await;
    // Writer B is held at its company's row, which it locks after reading
    // its still unmade reservation.
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM crm_companies WHERE id = $1 FOR UPDATE",
        origin
    )
    .fetch_one(&mut *held)
    .await
    .unwrap();

    // A writer that fails before reserving must not hang the barrier: at the
    // deadline the writer and the held transaction are dropped, naming the
    // stage.
    let stage = std::sync::Mutex::new("waiting for the reservation");
    let joined = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        tokio::join!(
        imports.create_contact(&owner, "Pat Doe", &[], Some(origin), request),
        async {
            let record: Uuid = reserved.recv().await.unwrap().payload().parse().unwrap();
            *stage.lock().unwrap() = "making the record as the other writer";
            // Meanwhile writer A made the contact under Origin; the user then
            // moved it to Globex and deleted Origin.
            sqlx::query!(
                "INSERT INTO crm_contacts (id, company_id, name, first_interaction, last_interaction, manually_created)
                 VALUES ($1, $2, 'Pat Doe', now(), now(), true)",
                record,
                globex
            )
            .execute(&mut *held)
            .await
            .unwrap();
            sqlx::query!(
                "UPDATE crm_import_requests SET made_at = now(), completed_at = now() WHERE record_id = $1",
                record
            )
            .execute(&mut *held)
            .await
            .unwrap();
            sqlx::query!("DELETE FROM crm_companies WHERE id = $1", origin)
                .execute(&mut *held)
                .await
                .unwrap();
            held.commit().await.unwrap();
            *stage.lock().unwrap() = "waiting for the writer to finish";
            record
        }
        )
    })
    .await;
    let Ok((stale, made)) = joined else {
        panic!("the barrier timed out {}", stage.lock().unwrap());
    };

    assert_eq!(stale.unwrap(), Imported::Replayed(made));
    let contacts =
        sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM crm_contacts WHERE name = 'Pat Doe'"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(contacts, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_team_move_while_a_filed_contact_is_written_is_a_team_change(pool: PgPool) {
    let Setup {
        imports,
        acme,
        team_id,
        ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let request = request(team_id);
    let elsewhere = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Elsewhere', $2)",
        elsewhere,
        MEMBER
    )
    .execute(&pool)
    .await
    .unwrap();
    // The user moves to another team once the company was read and the
    // request reserved, before the contact is written.
    sqlx::query!(
        "CREATE FUNCTION move_owner() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             UPDATE team_user SET team_id = (SELECT id FROM team WHERE name = 'Elsewhere')
             WHERE user_id = (SELECT owner_id FROM team WHERE id = NEW.team_id);
             RETURN NEW;
         END $$"
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "CREATE TRIGGER move_owner AFTER INSERT ON crm_import_requests
         FOR EACH ROW EXECUTE FUNCTION move_owner()",
    )
    .execute(&pool)
    .await
    .unwrap();

    let moved = imports
        .create_contact(&owner, "Pat Doe", &[], Some(acme), request)
        .await
        .unwrap_err();

    assert!(moved.team_changed(), "{moved:?}");
    let contacts =
        sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM crm_contacts WHERE name = 'Pat Doe'"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(contacts, 0);
    let made = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_import_requests WHERE made_at IS NOT NULL"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(made, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_denied_crm_in_the_same_team_is_refused_without_a_team_change(pool: PgPool) {
    let Setup {
        imports, team_id, ..
    } = setup(&pool).await;
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE user_id = $1",
        MEMBER
    )
    .execute(&pool)
    .await
    .unwrap();

    let denied = imports
        .create_company(&viewer(MEMBER), "Imported Co", None, request(team_id))
        .await
        .unwrap_err();

    assert!(!denied.team_changed(), "{denied:?}");
    assert!(
        matches!(denied, TransferError::Crm(CrmError::AccessDenied)),
        "{denied:?}"
    );
}

thread_local! {
    /// Where this thread's spans and events are rendered, while a test
    /// captures them.
    static CAPTURE: std::cell::RefCell<Option<Arc<std::sync::Mutex<Vec<String>>>>> =
        const { std::cell::RefCell::new(None) };
}

/// Renders every span field and event of a thread that captures them. It is
/// the global subscriber, so no callsite is cached as unused by a test on
/// another thread; threads that do not capture are ignored.
struct Captured;

impl Captured {
    fn push(line: String) {
        CAPTURE.with(|capture| {
            if let Some(lines) = capture.borrow().as_ref() {
                lines.lock().unwrap().push(line);
            }
        });
    }

    /// Capture this thread's telemetry into the returned lines.
    fn start() -> Arc<std::sync::Mutex<Vec<String>>> {
        use tracing_subscriber::layer::SubscriberExt;
        // Another capturing test may have installed it already.
        let _ =
            tracing::subscriber::set_global_default(tracing_subscriber::registry().with(Captured));
        let lines = Arc::new(std::sync::Mutex::new(Vec::new()));
        CAPTURE.with(|capture| *capture.borrow_mut() = Some(lines.clone()));
        lines
    }
}

struct Fields(String);

impl tracing::field::Visit for Fields {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write;
        let _ = write!(self.0, "{}={:?} ", field.name(), value);
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Captured {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _: &tracing::span::Id,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut fields = Fields(format!("span {} ", attrs.metadata().name()));
        attrs.record(&mut fields);
        Self::push(fields.0);
    }

    fn on_record(
        &self,
        _: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut fields = Fields("record ".into());
        values.record(&mut fields);
        Self::push(fields.0);
    }

    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        let mut fields = Fields(format!("event {} ", event.metadata().name()));
        event.record(&mut fields);
        Self::push(fields.0);
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn import_telemetry_records_outcomes_and_never_the_source_text(pool: PgPool) {
    let Setup {
        imports,
        acme,
        team_id,
        ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let captured = Captured::start();
    let pipeline_request = request(team_id);
    let pipeline = record(
        imports
            .create_deal_pipeline(&owner, "Imported deals", &["Open".into()], pipeline_request)
            .await
            .unwrap(),
    );

    // A deal whose link the database refuses, quoting it.
    let refused_link = imports
        .add_deal_entry(
            &owner,
            pipeline,
            &crm_core::record_import::ImportedDeal {
                company: acme,
                name: "Renewal".into(),
                stage: None,
                outcome: crm_core::record_import::ImportedOutcome::Open,
                amount: None,
                close_date: None,
                owner: None,
                link: "not-a-url-sentinel-5e1f".into(),
            },
            request(team_id),
        )
        .await;
    // A pipeline whose stages repeat, which the refusal names.
    let refused_stages = imports
        .create_deal_pipeline(
            &owner,
            "Other deals",
            &["Stage sentinel-77".into(), "Stage sentinel-77".into()],
            request(team_id),
        )
        .await;
    // A replay, and a request whose record was deleted.
    let replay = imports
        .create_deal_pipeline(&owner, "Imported deals", &["Open".into()], pipeline_request)
        .await
        .unwrap();
    let gone_request = request(team_id);
    let gone = record(
        imports
            .create_company(&owner, "Gone", None, gone_request)
            .await
            .unwrap(),
    );
    sqlx::query!("DELETE FROM crm_companies WHERE id = $1", gone)
        .execute(&pool)
        .await
        .unwrap();
    let unavailable = imports
        .create_company(&owner, "Gone", None, gone_request)
        .await
        .unwrap();

    assert!(refused_link.is_err());
    assert!(refused_stages.is_err());
    assert_eq!(replay, Imported::Replayed(pipeline));
    assert_eq!(unavailable, Imported::Unavailable);
    let captured = captured.lock().unwrap().join("\n");
    assert!(!captured.contains("sentinel-5e1f"), "{captured}");
    assert!(!captured.contains("sentinel-77"), "{captured}");
    assert!(captured.contains(r#"outcome="replayed""#), "{captured}");
    assert!(captured.contains(r#"outcome="unavailable""#), "{captured}");
    assert!(captured.contains(r#"error.kind="invalid"#), "{captured}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_moved_while_a_filed_contact_waits_on_its_company_writes_nothing(pool: PgPool) {
    let Setup {
        imports,
        acme,
        team_id,
        ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let request = request(team_id);
    let elsewhere = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Elsewhere', $2)",
        elsewhere,
        MEMBER
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut reserved = notify_reservations(&pool).await;
    // The writer waits on its company's row, after every check outside its
    // write transaction.
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM crm_companies WHERE id = $1 FOR UPDATE",
        acme
    )
    .fetch_one(&mut *held)
    .await
    .unwrap();
    let holder = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *held)
        .await
        .unwrap();

    // A failure must not hang the barrier: the writer and the held
    // transaction are dropped at the deadline, which names the stage.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let stage = std::sync::Mutex::new("waiting for the reservation");
    let joined = tokio::time::timeout_at(deadline, async {
        tokio::join!(
            imports.create_contact(&owner, "Pat Doe", &[], Some(acme), request),
            async {
                reserved.recv().await.unwrap();
                *stage.lock().unwrap() = "waiting for the writer to block on the company";
                // Only once the writer waits on the held company row, past every
                // check outside its write transaction, the member moves to
                // another team.
                blocked_by(&pool, holder, deadline).await;
                *stage.lock().unwrap() = "moving the member and releasing the company";
                sqlx::query!(
                    "UPDATE team_user SET team_id = $1 WHERE user_id = $2",
                    elsewhere,
                    OWNER
                )
                .execute(&pool)
                .await
                .unwrap();
                held.commit().await.unwrap();
                *stage.lock().unwrap() = "waiting for the writer to finish";
            }
        )
    })
    .await;
    let Ok((moved, _)) = joined else {
        panic!("the barrier timed out {}", stage.lock().unwrap());
    };

    let moved = moved.unwrap_err();
    assert!(moved.team_changed(), "{moved:?}");
    let contacts =
        sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM crm_contacts WHERE name = 'Pat Doe'"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(contacts, 0);
    let made = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_import_requests WHERE made_at IS NOT NULL"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(made, 0);
}

/// Returns once another backend waits on a lock that backend `holder` holds.
/// Each check is one query; nothing sleeps. Panics at `deadline`.
async fn blocked_by(pool: &PgPool, holder: i32, deadline: tokio::time::Instant) {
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

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_left_every_team_is_refused_as_a_team_change(pool: PgPool) {
    let Setup {
        imports, team_id, ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    sqlx::query!("DELETE FROM team_user WHERE user_id = $1", OWNER)
        .execute(&pool)
        .await
        .unwrap();

    let company = imports
        .create_company(&owner, "Imported Co", None, request(team_id))
        .await
        .unwrap_err();
    let contact = imports
        .create_contact(&owner, "Pat Doe", &[], None, request(team_id))
        .await
        .unwrap_err();
    let pipeline = imports
        .create_deal_pipeline(&owner, "Imported deals", &["Open".into()], request(team_id))
        .await
        .unwrap_err();
    let looked_up = imports
        .requested(&owner, ImportRecordKind::Company, request(team_id), None)
        .await
        .unwrap_err();

    for error in [&company, &contact, &pipeline, &looked_up] {
        assert!(error.team_changed(), "{error:?}");
        assert_eq!(error.import_error_kind(), "team_changed");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_who_leaves_while_their_contact_is_finished_completes_nothing(pool: PgPool) {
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
        "pat.home@imported.example.com".into(),
    ];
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
    // The finishing writer waits on the receipt row inside its completion
    // transaction.
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT request_id FROM crm_import_requests WHERE request_id = $1 FOR UPDATE",
        request.id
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
            imports.create_contact(&owner, "Pat Doe", &emails, None, request),
            async {
                blocked_by(&pool, holder, deadline).await;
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
        panic!("the completion never waited on its receipt before the deadline");
    };

    let left = left.unwrap_err();
    assert!(left.team_changed(), "{left:?}");
    let completed = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_import_requests WHERE request_id = $1 AND completed_at IS NOT NULL"#,
        request.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(completed, 0);
}

/// A made contact whose further address is still to be added, for
/// `request` in the owner's team.
async fn unfinished_contact(crm: &Crm, access: &Access, request: ImportRequest, emails: &[String]) {
    let team = team_receipt(access, &viewer(OWNER)).await;
    crm.import_contact(
        ImportContactParent::Team(&team),
        request,
        "Pat Doe",
        Some(&emails[0]),
        false,
    )
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_finished_before_its_team_is_deleted_completes_and_the_deletion_waits(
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
    let request = request(team_id);
    let emails: Vec<String> = vec![
        "pat@imported.example.com".into(),
        "pat.home@imported.example.com".into(),
    ];
    unfinished_contact(&crm, &access, request, &emails).await;
    // The completion, holding the team row, waits on its receipt.
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT request_id FROM crm_import_requests WHERE request_id = $1 FOR UPDATE",
        request.id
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
            imports.create_contact(&owner, "Pat Doe", &emails, None, request),
            super::imports::delete_team_when(&pool, team_id, &start_delete),
            async {
                let writer = super::imports::backend_blocked_by(&pool, holder, deadline).await;
                start_delete.notify_one();
                super::imports::deletion_waits_on_team_row(&pool, writer, deadline).await;
                held.commit().await.unwrap();
            }
        )
    })
    .await;
    let Ok((finished, deleted, _)) = joined else {
        panic!("the barrier timed out");
    };

    assert!(matches!(finished, Ok(Imported::Resumed(_))), "{finished:?}");
    deleted.unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_finished_after_its_team_is_deleted_is_a_team_change(pool: PgPool) {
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
        "pat.home@imported.example.com".into(),
    ];
    unfinished_contact(&crm, &access, request, &emails).await;
    // The deletion holds the team row, uncommitted, while the contact's
    // further address is added.
    let mut deleting = pool.begin().await.unwrap();
    sqlx::query!("DELETE FROM team WHERE id = $1", team_id)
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
            imports.create_contact(&owner, "Pat Doe", &emails, None, request),
            async {
                super::imports::backend_blocked_by(&pool, deleter, deadline).await;
                deleting.commit().await.unwrap();
            }
        )
    })
    .await;
    let Ok((finished, _)) = joined else {
        panic!("the barrier timed out");
    };

    let error = finished.unwrap_err();
    assert!(error.team_changed(), "{error:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_company_whose_team_is_deleted_after_its_reservation_is_a_team_change(pool: PgPool) {
    let Setup {
        imports, team_id, ..
    } = setup(&pool).await;
    let owner = viewer(OWNER);
    let request = request(team_id);
    // The create is held at its domain lock, after reserving the request and
    // before its transaction holds the team.
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
        format!("{team_id}:imported.example.com")
    )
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
            imports.create_company(&owner, "Imported Co", Some("imported.example.com"), request),
            async {
                super::imports::backend_blocked_by(&pool, holder, deadline).await;
                sqlx::query!("DELETE FROM team WHERE id = $1", team_id)
                    .execute(&pool)
                    .await
                    .unwrap();
                held.commit().await.unwrap();
            }
        )
    })
    .await;
    let Ok((created, _)) = joined else {
        panic!("the barrier timed out");
    };

    let error = created.unwrap_err();
    assert!(error.team_changed(), "{error:?}");
}

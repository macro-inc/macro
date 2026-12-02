use super::helpers::*;
use crate::domain::companies_repo::{CompaniesRepository, CrmCreationContext};
use crate::domain::model::CrmError;
use crate::outbound::companies_repo::CompaniesRepositoryImpl;
use chrono::Utc;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn manual_contact_replay_stays_scoped_to_its_company(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    let company = insert_company(&pool, team_id, true, &[]).await?;
    let other = insert_company(&pool, team_id, true, &[]).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let id = Uuid::now_v7();
    let now = Utc::now();
    let (first, replay) = tokio::try_join!(
        repo.create_contact_for_company_with_id(
            &team_id,
            &company,
            None,
            "Contact",
            false,
            CrmCreationContext {
                now,
                id: Some(id),
                attribution: activity::Attribution::direct(activity::Actor::new_from_bot(
                    bot_id::MACRO_SYSTEM_BOT_ID,
                )),
                import: None,
            },
        ),
        repo.create_contact_for_company_with_id(
            &team_id,
            &company,
            None,
            "Contact",
            false,
            CrmCreationContext {
                now,
                id: Some(id),
                attribution: activity::Attribution::direct(activity::Actor::new_from_bot(
                    bot_id::MACRO_SYSTEM_BOT_ID,
                )),
                import: None,
            },
        ),
    )?;
    assert_eq!(first.id, id);
    assert_eq!(replay.id, id);
    assert_eq!(replay.company_id, Some(company));
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM activity_events WHERE entity_type = 'crm_contact' AND entity_id = $1 AND action = 'created'",
    )
    .bind(id.to_string())
    .fetch_one(&pool)
    .await?;
    assert_eq!(events, 1);
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            &team_id,
            &other,
            None,
            "Contact",
            false,
            CrmCreationContext {
                now,
                id: Some(id),
                attribution: activity::Attribution::direct(activity::Actor::new_from_bot(
                    bot_id::MACRO_SYSTEM_BOT_ID,
                )),
                import: None,
            },
        )
        .await,
        Err(CrmError::ContactAlreadyExistsForCompany)
    ));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_contact_inserts_contact(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();
    let contact = repo
        .create_contact_for_company(
            &team_id,
            &company_id,
            Some("Jane@Example.com"),
            "Jane",
            now,
            false,
        )
        .await?;

    // Email is stored lowercased; the contact starts visible and both
    // interaction endpoints seed from `now`.
    assert_eq!(contact.email.as_deref(), Some("jane@example.com"));
    assert_eq!(contact.name.as_deref(), Some("Jane"));
    assert_eq!(contact.company_id, Some(company_id));
    assert!(!contact.hidden);
    assert_eq!(
        contact.first_interaction.timestamp_micros(),
        now.timestamp_micros()
    );
    assert_eq!(
        contact.last_interaction.timestamp_micros(),
        now.timestamp_micros()
    );

    let listed = repo
        .list_contacts_for_company(&team_id, &company_id, false)
        .await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, contact.id);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_contact_rejects_duplicate_email(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.create_contact_for_company(
        &team_id,
        &company_id,
        Some("jane@example.com"),
        "Jane",
        Utc::now(),
        false,
    )
    .await?;

    // Case-insensitive: normalization lowercases before the insert.
    let err = repo
        .create_contact_for_company(
            &team_id,
            &company_id,
            Some("JANE@example.com"),
            "Jane 2",
            Utc::now(),
            false,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::ContactAlreadyExistsForCompany));

    assert_eq!(count_contacts(&pool, company_id).await?, 1);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_contact_accepts_explicit_cross_domain_links(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    for email in ["jane@other.com", "jane@gmail.com", "jane@sub.acme.com"] {
        let contact = repo
            .create_contact_for_company(
                &team_id,
                &company_id,
                Some(email),
                "Jane",
                Utc::now(),
                false,
            )
            .await?;
        assert_eq!(contact.email.as_deref(), Some(email));
        assert_eq!(contact.company_id, Some(company_id));
    }
    assert_eq!(count_contacts(&pool, company_id).await?, 3);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_contact_accepts_any_company_domain(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;
    // Multi-domain company: any of its domains is a valid email domain,
    // matched case-insensitively.
    let company_id = insert_company(&pool, team_id, true, &["example.com", "Acme.io"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.create_contact_for_company(
        &team_id,
        &company_id,
        Some("jane@example.com"),
        "Jane",
        Utc::now(),
        false,
    )
    .await?;
    repo.create_contact_for_company(
        &team_id,
        &company_id,
        Some("jane@EXAMPLE.ORG"),
        "Jane",
        Utc::now(),
        false,
    )
    .await?;
    assert_eq!(count_contacts(&pool, company_id).await?, 2);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_contact_accepts_personal_email_at_any_company(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;
    let solo_id = insert_company(&pool, team_id, true, &[]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    for company in [company_id, solo_id] {
        let contact = repo
            .create_contact_for_company(
                &team_id,
                &company,
                Some("Jane@Example.net"),
                "Jane",
                Utc::now(),
                false,
            )
            .await?;
        assert_eq!(contact.email.as_deref(), Some("jane@example.net"));
    }
    let err = repo
        .create_contact_for_company(
            &team_id,
            &solo_id,
            Some("jane@example.net"),
            "Jane again",
            Utc::now(),
            false,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::ContactAlreadyExistsForCompany));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_contact_without_email(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;
    let company_id = insert_company(&pool, team_id, true, &[]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // Email-less contacts never conflict with each other.
    for name in ["Jane", "John"] {
        let contact = repo
            .create_contact_for_company(&team_id, &company_id, None, name, Utc::now(), false)
            .await?;
        assert_eq!(contact.email, None);
        assert_eq!(contact.name.as_deref(), Some(name));
    }
    assert_eq!(count_contacts(&pool, company_id).await?, 2);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_contact_cross_team_company_not_found(pool: PgPool) -> anyhow::Result<()> {
    let team_a = Uuid::now_v7();
    let team_b = Uuid::now_v7();
    seed_team(&pool, team_a, "macro|owner-a@example.com").await?;
    seed_team(&pool, team_b, "macro|owner-b@example.com").await?;
    enable_crm_for_team(&pool, team_a).await?;
    enable_crm_for_team(&pool, team_b).await?;
    let company_id = insert_company(&pool, team_a, true, &["example.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let err = repo
        .create_contact_for_company(
            &team_b,
            &company_id,
            Some("jane@example.com"),
            "Jane",
            Utc::now(),
            true,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::CompanyNotFoundForTeam));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_contact_hidden_company_semantics(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_company_hidden(&team_id, &company_id, true).await?;

    // Members can't reach a hidden company.
    let err = repo
        .create_contact_for_company(
            &team_id,
            &company_id,
            Some("jane@example.com"),
            "Jane",
            Utc::now(),
            false,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::CompanyNotFoundForTeam));

    // Admin/owner can, and the new contact inherits `hidden`.
    let contact = repo
        .create_contact_for_company(
            &team_id,
            &company_id,
            Some("jane@example.com"),
            "Jane",
            Utc::now(),
            true,
        )
        .await?;
    assert!(contact.hidden);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_contact_is_available_without_email_consent(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    // Records are available without legacy settings or mailbox consent.
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let contact = repo
        .create_contact_for_company(
            &team_id,
            &company_id,
            Some("jane@example.com"),
            "Jane",
            Utc::now(),
            false,
        )
        .await?;
    assert_eq!(contact.company_id, Some(company_id));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn populate_merges_into_manual_contact(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    seed_team(&pool, team_id, owner).await?;
    enable_crm_for_team(&pool, team_id).await?;
    let link_id = insert_email_link(&pool, owner, "owner@example.com").await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let contact = repo
        .create_contact_for_company(
            &team_id,
            &company_id,
            Some("jane@example.com"),
            "Jane",
            Utc::now(),
            false,
        )
        .await?;

    // A populate for the same email upserts onto the manual row: the
    // manual name wins (first non-NULL), no second contact appears.
    let now = Utc::now();
    consent_to_mailbox(&pool, team_id, link_id).await?;
    insert_interaction(&pool, link_id, "jane@example.com", Utc::now(), true).await?;
    repo.populate_contact(
        &team_id,
        &link_id,
        "example.com",
        "jane@example.com",
        Some("Jane Doe (observed)"),
        now,
        now,
        true,
    )
    .await?;

    assert_eq!(count_contacts(&pool, company_id).await?, 1);
    let listed = repo
        .list_contacts_for_company(&team_id, &company_id, false)
        .await?;
    assert_eq!(listed[0].id, contact.id);
    assert_eq!(listed[0].name.as_deref(), Some("Jane"));

    // The populate attached a source row; tearing that link down again
    // must keep the manual contact (manually_created shields it from
    // the no-sources orphan cleanup).
    let outcome = repo
        .depopulate_contact(&team_id, &link_id, "example.com", "jane@example.com")
        .await?;
    // Only the source row goes; the manual contact and its company stay.
    assert!(outcome.source_deleted);
    assert!(!outcome.contact_deleted);
    assert!(!outcome.company_deleted);
    assert_eq!(count_contacts(&pool, company_id).await?, 1);
    assert_eq!(count_sources_for_company(&pool, company_id).await?, 0);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn manual_rows_survive_link_teardown(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    seed_team(&pool, team_id, owner).await?;
    enable_crm_for_team(&pool, team_id).await?;
    let link_id = insert_email_link(&pool, owner, "owner@example.com").await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());

    // A fully manual company (no contacts) and a derived company with a
    // populated contact + a manual contact side by side.
    let manual_company = repo
        .create_company_for_team(&team_id, Some("manual.com"), "Manual Co", Utc::now())
        .await?;
    let derived_company = insert_company(&pool, team_id, true, &["example.com"]).await?;
    insert_contact_with_source(&pool, derived_company, "bob@example.com", link_id).await?;
    let manual_contact = repo
        .create_contact_for_company(
            &team_id,
            &derived_company,
            Some("jane@example.com"),
            "Jane",
            Utc::now(),
            false,
        )
        .await?;

    repo.depopulate_link_in_team(&team_id, &link_id).await?;

    // The populated contact (last source dropped) is gone; the manual
    // contact keeps its company alive; the empty manual company also
    // survives.
    let listed = repo
        .list_contacts_for_company(&team_id, &derived_company, false)
        .await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, manual_contact.id);
    assert_eq!(
        count_companies_for_domain(&pool, team_id, "manual.com").await?,
        1
    );
    let _ = manual_company;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn shared_email_preserves_every_company_opt_out(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team).await?;
    let enabled = insert_company(&pool, team, true, &["example.com"]).await?;
    let disabled = insert_company(&pool, team, false, &["other.com"]).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    for company in [enabled, disabled] {
        repo.create_contact_for_company(
            &team,
            &company,
            Some("jane@example.com"),
            "Jane",
            Utc::now(),
            false,
        )
        .await?;
    }
    let inputs = vec![
        "jane@example.com".to_string(),
        "missing@example.com".to_string(),
        "jane@example.com".to_string(),
    ];
    let before = repo.crm_scope_precheck(&team, &[], &inputs).await?;
    assert_eq!(before.addresses.len(), inputs.len());
    assert_eq!(
        before
            .addresses
            .iter()
            .map(|row| &row.address)
            .collect::<Vec<_>>(),
        inputs.iter().collect::<Vec<_>>()
    );
    assert!(before.addresses[0].exists);
    assert!(!before.addresses[0].email_sync);
    assert!(!before.addresses[1].exists);
    assert!(!before.addresses[2].email_sync);
    repo.set_company_hidden(&team, &disabled, true).await?;
    let after = repo.crm_scope_precheck(&team, &[], &inputs).await?;
    assert_eq!(after.addresses.len(), inputs.len());
    assert!(after.addresses[0].contact_hidden);
    assert!(after.addresses[0].company_hidden);
    assert!(!after.addresses[0].email_sync);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_less_address_scope_preserves_visibility_and_duplicate_opt_outs(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@example.com").await?;
    let contact = Uuid::now_v7();
    sqlx::query!("INSERT INTO crm_contacts (id, team_id, email, first_interaction, last_interaction) VALUES ($1, $2, 'person@example.com', now(), now())", contact, team).execute(&pool).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let addresses = vec!["person@example.com".to_owned()];
    let before = repo.crm_scope_precheck(&team, &[], &addresses).await?;
    assert!(before.addresses[0].exists);
    assert!(before.addresses[0].email_sync);
    assert!(!before.addresses[0].contact_hidden);
    assert!(!before.addresses[0].company_hidden);
    sqlx::query!(
        "UPDATE crm_contacts SET hidden = TRUE WHERE id = $1",
        contact
    )
    .execute(&pool)
    .await?;
    let hidden = repo.crm_scope_precheck(&team, &[], &addresses).await?;
    assert!(hidden.addresses[0].contact_hidden);
    sqlx::query!(
        "UPDATE crm_contacts SET hidden = FALSE WHERE id = $1",
        contact
    )
    .execute(&pool)
    .await?;
    let disabled = insert_company(&pool, team, false, &["other.example.com"]).await?;
    repo.create_contact_for_company(
        &team,
        &disabled,
        Some("person@example.com"),
        "Person",
        Utc::now(),
        false,
    )
    .await?;
    assert!(
        !repo
            .crm_scope_precheck(&team, &[], &addresses)
            .await?
            .addresses[0]
            .email_sync
    );
    let other_team = Uuid::now_v7();
    seed_team(&pool, other_team, "macro|other@example.com").await?;
    assert!(
        !repo
            .crm_scope_precheck(&other_team, &[], &addresses)
            .await?
            .addresses[0]
            .exists
    );
    Ok(())
}

/// A stale writer of a contact whose record was merged away does not bring
/// the retired id back.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stale_import_writer_does_not_remake_a_deleted_contact(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::domain::import_requests::{ImportMark, ImportRecordKind, ImportRequest};
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let request = ImportRequest {
        team_id,
        id: Uuid::now_v7(),
    };
    let reservation = repo
        .reserve_import_request(&request, ImportRecordKind::Contact)
        .await?;
    let mark = Some(ImportMark {
        request,
        record_id: reservation.record_id,
        completed: false,
        member: None,
    });
    let now = Utc::now();
    repo.create_contact_for_team_with_id(
        &team_id,
        None,
        "Imported",
        CrmCreationContext {
            now,
            id: Some(reservation.record_id),
            attribution: activity::Attribution::direct(activity::Actor::new_from_bot(
                bot_id::MACRO_SYSTEM_BOT_ID,
            )),
            import: mark.clone(),
        },
    )
    .await?;
    sqlx::query!(
        "DELETE FROM crm_contacts WHERE id = $1",
        reservation.record_id
    )
    .execute(&pool)
    .await?;

    let stale = repo
        .create_contact_for_team_with_id(
            &team_id,
            None,
            "Imported",
            CrmCreationContext {
                now,
                id: Some(reservation.record_id),
                attribution: activity::Attribution::direct(activity::Actor::new_from_bot(
                    bot_id::MACRO_SYSTEM_BOT_ID,
                )),
                import: mark,
            },
        )
        .await;

    assert!(
        matches!(stale, Err(CrmError::ImportRequestAlreadyMade)),
        "{stale:?}"
    );
    let contacts = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_contacts WHERE id = $1"#,
        reservation.record_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(contacts, 0);
    Ok(())
}

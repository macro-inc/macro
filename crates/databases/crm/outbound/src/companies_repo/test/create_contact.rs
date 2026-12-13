use super::helpers::*;
use crate::companies_repo::CompaniesRepositoryImpl;
use chrono::Utc;
use crm_core::companies_repo::{CompaniesRepository, ContactCompanyTarget, ManualCreateOptions};
use crm_core::model::CrmError;
use crm_core::record_visibility::PrivateRecordEligibility;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn manual_contact_replay_stays_scoped_to_its_company(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    let company = insert_company(&pool, team_id, true, &[]).await?;
    let other = insert_company(&pool, team_id, true, &[]).await?;
    let repo = CompaniesRepositoryImpl::new(pool);
    let id = Uuid::now_v7();
    let now = Utc::now();
    let (first, replay) = tokio::try_join!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id,
                company_id: company,
                include_hidden: false,
            },
            None,
            "Contact",
            now,
            ManualCreateOptions {
                id: Some(id),
                ..Default::default()
            },
        ),
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id,
                company_id: company,
                include_hidden: false,
            },
            None,
            "Contact",
            now,
            ManualCreateOptions {
                id: Some(id),
                ..Default::default()
            },
        ),
    )?;
    assert_eq!(first.id, id);
    assert_eq!(replay.id, id);
    assert_eq!(replay.company_id, Some(company));
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id,
                company_id: other,
                include_hidden: false,
            },
            None,
            "Contact",
            now,
            ManualCreateOptions {
                id: Some(id),
                ..Default::default()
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
        .list_contacts_for_company_for_viewer(&team_id, &company_id, false, None)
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
    repo.set_company_hidden_for_viewer(&team_id, &company_id, true, None)
        .await?;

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
    let company_id = insert_company(&pool, team_id, true, &["acme.example.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let contact = repo
        .create_contact_for_company(
            &team_id,
            &company_id,
            Some("jane@acme.example.com"),
            "Jane",
            Utc::now(),
            false,
        )
        .await?;

    // A populate for the same email upserts onto the manual row: the
    // manual name wins (first non-NULL), no second contact appears.
    let now = Utc::now();
    consent_to_mailbox(&pool, team_id, link_id).await?;
    insert_interaction(&pool, link_id, "jane@acme.example.com", Utc::now(), true).await?;
    repo.populate_contact(
        &team_id,
        &link_id,
        "acme.example.com",
        "jane@acme.example.com",
        Some("Jane Doe (observed)"),
        now,
        now,
        true,
    )
    .await?;

    assert_eq!(count_contacts(&pool, company_id).await?, 1);
    let listed = repo
        .list_contacts_for_company_for_viewer(&team_id, &company_id, false, None)
        .await?;
    assert_eq!(listed[0].id, contact.id);
    assert_eq!(listed[0].name.as_deref(), Some("Jane"));

    // The populate attached a source row; tearing that link down again
    // must keep the manual contact (manually_created shields it from
    // the no-sources orphan cleanup).
    let outcome = repo
        .depopulate_contact(
            &team_id,
            &link_id,
            "acme.example.com",
            "jane@acme.example.com",
        )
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
        .list_contacts_for_company_for_viewer(&team_id, &derived_company, false, None)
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
    let before = repo
        .crm_scope_precheck_for_viewer(&team, &[], &inputs, None)
        .await?;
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
    repo.set_company_hidden_for_viewer(&team, &disabled, true, None)
        .await?;
    let after = repo
        .crm_scope_precheck_for_viewer(&team, &[], &inputs, None)
        .await?;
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
    let before = repo
        .crm_scope_precheck_for_viewer(&team, &[], &addresses, None)
        .await?;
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
    let hidden = repo
        .crm_scope_precheck_for_viewer(&team, &[], &addresses, None)
        .await?;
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
            .crm_scope_precheck_for_viewer(&team, &[], &addresses, None)
            .await?
            .addresses[0]
            .email_sync
    );
    let other_team = Uuid::now_v7();
    seed_team(&pool, other_team, "macro|other@example.com").await?;
    assert!(
        !repo
            .crm_scope_precheck_for_viewer(&other_team, &[], &addresses, None)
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
    use crm_core::import_requests::{ImportMark, ImportRecordKind, ImportRequest};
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
        now,
        ManualCreateOptions {
            id: Some(reservation.record_id),
            import: mark.clone(),
            actor: None,
            ..Default::default()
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
            now,
            ManualCreateOptions {
                id: Some(reservation.record_id),
                import: mark,
                actor: None,
                ..Default::default()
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

async fn insert_user(pool: &PgPool, user_id: &str) -> anyhow::Result<()> {
    let account = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user(id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
    )
    .bind(account)
    .bind(user_id)
    .bind(format!("fixture-{account}"))
    .execute(pool)
    .await?;
    sqlx::query(r#"INSERT INTO "User"(id, email, macro_user_id) VALUES ($1, $1, $2)"#)
        .bind(user_id)
        .bind(account)
        .execute(pool)
        .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn owner_creating_contact_at_blocked_or_archived_private_domain_never_downgrades_to_team(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let teammate = "macro|teammate@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, teammate).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();

    // 1. Owner's active private company on an explicitly blocked domain.
    let blocked_private =
        insert_company(&pool, team, true, &["blocked-private.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        blocked_private,
        owner,
    )
    .execute(&pool)
    .await?;
    repo.block_domain(&team, "blocked-private.example.com")
        .await?;

    // Non-owner still gets generic private-domain refusal.
    assert!(matches!(
        repo.create_contact_for_email_domain_with_id(
            &team,
            "outsider@blocked-private.example.com",
            "Teammate Attempt",
            now,
            ManualCreateOptions {
                actor: Some(teammate),
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::CompanyDomainTaken(None))
    ));

    // Owner keeps the private parent without lifting the mail block.
    let kept = repo
        .create_contact_for_email_domain_with_id(
            &team,
            "vip@blocked-private.example.com",
            "Owner Contact",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(kept.company_id, Some(blocked_private));
    let still_blocked = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM crm_blocked_domains WHERE team_id = $1 AND domain = 'blocked-private.example.com') AS "exists!""#,
        team,
    )
    .fetch_one(&pool)
    .await?;
    assert!(still_blocked);

    // 2. Owner's active private company with legacy email_sync = false.
    let sync_off_private =
        insert_company(&pool, team, false, &["sync-off-private.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        sync_off_private,
        owner,
    )
    .execute(&pool)
    .await?;
    let kept_sync_off = repo
        .create_contact_for_email_domain_with_id(
            &team,
            "vip@sync-off-private.example.com",
            "Sync Off Owner Contact",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(kept_sync_off.company_id, Some(sync_off_private));

    // 3. Owner's archived private company refuses explicitly instead of creating
    // a Team-visible unfiled contact.
    let archived_private =
        insert_company(&pool, team, true, &["archived-private.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2, hidden = TRUE WHERE id = $1",
        archived_private,
        owner,
    )
    .execute(&pool)
    .await?;
    assert!(matches!(
        repo.create_contact_for_email_domain_with_id(
            &team,
            "vip@archived-private.example.com",
            "Archived Attempt",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::CompanyHidden)
    ));
    let unfiled_leaked = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!" FROM crm_contacts WHERE team_id = $1 AND LOWER(email) = 'vip@archived-private.example.com'"#,
        team,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(unfiled_leaked, 0);

    // 4. Blocked Team domains keep their unfiled Team fallback.
    repo.block_domain(&team, "blocked-team.example.com").await?;
    let team_unfiled = repo
        .create_contact_for_email_domain_with_id(
            &team,
            "person@blocked-team.example.com",
            "Blocked Team Contact",
            now,
            ManualCreateOptions {
                actor: Some(teammate),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(team_unfiled.company_id, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_contact_aliases_and_private_domains_stay_reserved_across_manual_contact_creation(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let teammate = "macro|teammate@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, teammate).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();

    let team_company = insert_company(&pool, team, true, &["team.example.com"]).await?;
    let private_company = insert_company(&pool, team, true, &["private.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        private_company,
        owner,
    )
    .execute(&pool)
    .await?;

    // Standalone private contact with an alias on the Team company's domain.
    let standalone_private = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts(id, team_id, email, visibility, user_id, first_interaction, last_interaction) VALUES ($1, $2, 'solo@personal.example.com', 'private', $3, now(), now())",
        standalone_private, team, owner,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_contact_emails(contact_id, email) VALUES ($1, 'private-alias@team.example.com')",
        standalone_private,
    )
    .execute(&pool)
    .await?;

    // Contact inheriting private ownership from a private company, holding a
    // further alias on the Team company's domain.
    let private_child = insert_contact(&pool, private_company, "child@private.example.com").await?;
    sqlx::query!(
        "INSERT INTO crm_contact_emails(contact_id, email) VALUES ($1, 'child-alias@team.example.com')",
        private_child,
    )
    .execute(&pool)
    .await?;

    // Neither company-scoped nor team-level creation may create a Team-visible
    // duplicate holding a private contact's alias.
    for reserved_email in [
        "private-alias@team.example.com",
        "child-alias@team.example.com",
    ] {
        assert!(
            matches!(
                repo.create_contact_for_company_with_id(
                    ContactCompanyTarget {
                        team_id: team,
                        company_id: team_company,
                        include_hidden: false,
                    },
                    Some(reserved_email),
                    "Duplicate Attempt",
                    now,
                    ManualCreateOptions {
                        actor: Some(teammate),
                        ..Default::default()
                    },
                )
                .await,
                Err(CrmError::ContactAlreadyExistsForTeam)
            ),
            "company-scoped create leaked {reserved_email}"
        );
        assert!(
            matches!(
                repo.create_contact_for_email_domain_with_id(
                    &team,
                    reserved_email,
                    "Duplicate Attempt",
                    now,
                    ManualCreateOptions {
                        actor: Some(teammate),
                        ..Default::default()
                    },
                )
                .await,
                Err(CrmError::ContactAlreadyExistsForTeam)
            ),
            "domain create leaked {reserved_email}"
        );
        assert!(
            matches!(
                repo.create_contact_for_team_with_id(
                    &team,
                    Some(reserved_email),
                    "Duplicate Attempt",
                    now,
                    ManualCreateOptions {
                        actor: Some(teammate),
                        ..Default::default()
                    },
                )
                .await,
                Err(CrmError::ContactAlreadyExistsForTeam)
            ),
            "unfiled create leaked {reserved_email}"
        );
    }

    // Company-scoped creation under a Team company also refuses emails at
    // another member's private company domain, even when blocked.
    for blocked in [false, true] {
        if blocked {
            repo.block_domain(&team, "private.example.com").await?;
        }
        assert!(
            matches!(
                repo.create_contact_for_company_with_id(
                    ContactCompanyTarget {
                        team_id: team,
                        company_id: team_company,
                        include_hidden: false,
                    },
                    Some("unseen@private.example.com"),
                    "Private Domain Attempt",
                    now,
                    ManualCreateOptions {
                        actor: Some(teammate),
                        ..Default::default()
                    },
                )
                .await,
                Err(CrmError::CompanyDomainTaken(None))
            ),
            "company-scoped create must refuse private domain (blocked={blocked})"
        );
    }

    // The private owner may still add a person at their own private domain, and
    // teammates may still add contacts at unused addresses on Team domains.
    let owner_added = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: private_company,
                include_hidden: false,
            },
            Some("owner-added@private.example.com"),
            "Owner Added",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(owner_added.company_id, Some(private_company));

    let fresh = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: team_company,
                include_hidden: false,
            },
            Some("fresh@team.example.com"),
            "Fresh Teammate Contact",
            now,
            ManualCreateOptions {
                actor: Some(teammate),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(fresh.company_id, Some(team_company));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_scoped_create_refuses_archived_private_parent_even_for_owner_admin(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let admin = "macro|admin@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, admin).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();

    // 1. Active private parent allows owner creation (including with include_hidden = true).
    let private_company = insert_company(&pool, team, true, &["private.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        private_company,
        owner,
    )
    .execute(&pool)
    .await?;
    let replay_id = Uuid::now_v7();
    let created = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: private_company,
                include_hidden: true,
            },
            Some("existing@private.example.com"),
            "Existing Private Contact",
            now,
            ManualCreateOptions {
                id: Some(replay_id),
                actor: Some(owner),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(created.id, replay_id);
    assert_eq!(created.company_id, Some(private_company));

    // 2. Once archived, fresh inserts under the private parent are refused with
    // CompanyHidden even when the owner acts with admin include_hidden = true.
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        private_company,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_contacts SET hidden = TRUE WHERE id = $1",
        replay_id,
    )
    .execute(&pool)
    .await?;

    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: private_company,
                include_hidden: true,
            },
            Some("fresh@private.example.com"),
            "Fresh Attempt",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::CompanyHidden)
    ));
    let leaked: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_contacts WHERE company_id = $1 AND LOWER(email) = 'fresh@private.example.com'",
    )
    .bind(private_company)
    .fetch_one(&pool)
    .await?;
    assert_eq!(leaked, 0);

    // Replaying an already-committed contact ID under the now-archived private
    // parent remains idempotent for the owner admin.
    let replayed = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: private_company,
                include_hidden: true,
            },
            Some("existing@private.example.com"),
            "Existing Private Contact",
            now,
            ManualCreateOptions {
                id: Some(replay_id),
                actor: Some(owner),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(replayed.id, replay_id);

    // Another admin still gets 404 (CompanyNotFoundForTeam), never CompanyHidden.
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: private_company,
                include_hidden: true,
            },
            Some("other@private.example.com"),
            "Other Admin Attempt",
            now,
            ManualCreateOptions {
                actor: Some(admin),
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::CompanyNotFoundForTeam)
    ));

    // 3. Existing admin behavior for archived Team companies is preserved.
    let archived_team = insert_company(&pool, team, true, &["archived-team.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        archived_team,
    )
    .execute(&pool)
    .await?;
    let team_contact = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: archived_team,
                include_hidden: true,
            },
            Some("person@archived-team.example.com"),
            "Archived Team Contact",
            now,
            ManualCreateOptions {
                actor: Some(admin),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(team_contact.company_id, Some(archived_team));
    assert!(team_contact.hidden);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn atomic_domain_contact_creation_leaves_no_orphan_company_on_private_alias_refusal(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::companies_repo::NewDomainContact;

    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let teammate = "macro|teammate@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, teammate).await?;
    sqlx::query(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'owner'), ($1, $3, 'member')",
    )
    .bind(team)
    .bind(owner)
    .bind(teammate)
    .execute(&pool)
    .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();

    // Owner holds a private contact with a further alias on an untracked domain.
    let solo_private = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts(id, team_id, email, visibility, user_id, first_interaction, last_interaction) VALUES ($1, $2, 'solo@personal.example.com', 'private', $3, now(), now())",
        solo_private, team, owner,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_contact_emails(contact_id, email) VALUES ($1, 'reserved@untracked.example.com')",
        solo_private,
    )
    .execute(&pool)
    .await?;

    // Refused private alias on an untracked domain must leave zero company,
    // domain, contact, or pending directory rows.
    assert!(matches!(
        repo.create_contact_with_domain_company(
            &team,
            NewDomainContact {
                domain: "untracked.example.com",
                company_name: "untracked.example.com",
                email: "reserved@untracked.example.com",
                contact_name: "Reserved Alias",
                now,
                actor: Some(teammate),
            },
        )
        .await,
        Err(CrmError::ContactAlreadyExistsForTeam)
    ));
    let orphan_domains: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_domains WHERE team_id = $1 AND LOWER(domain) = 'untracked.example.com'",
    )
    .bind(team)
    .fetch_one(&pool)
    .await?;
    let orphan_companies: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM crm_companies WHERE team_id = $1")
            .bind(team)
            .fetch_one(&pool)
            .await?;
    let orphan_directory: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_domain_directory WHERE LOWER(domain) = 'untracked.example.com'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(orphan_domains, 0);
    assert_eq!(orphan_companies, 0);
    assert_eq!(orphan_directory, 0);

    // An unfiled duplicate contact also rolls back the newly inserted company
    // without leaving a directory entry behind.
    repo.create_contact_for_team(&team, Some("unfiled@rollback.example.com"), "Unfiled", now)
        .await?;
    assert!(matches!(
        repo.create_contact_with_domain_company(
            &team,
            NewDomainContact {
                domain: "rollback.example.com",
                company_name: "rollback.example.com",
                email: "unfiled@rollback.example.com",
                contact_name: "Duplicate Unfiled",
                now,
                actor: Some(teammate),
            },
        )
        .await,
        Err(CrmError::ContactAlreadyExistsForCompany)
    ));
    let rollback_directory: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_domain_directory WHERE LOWER(domain) = 'rollback.example.com'",
    )
    .fetch_one(&pool)
    .await?;
    let rollback_companies: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM crm_companies WHERE team_id = $1")
            .bind(team)
            .fetch_one(&pool)
            .await?;
    assert_eq!(rollback_directory, 0);
    assert_eq!(rollback_companies, 0);

    // An unused address on that same untracked domain creates both records and
    // a pending worker-resolvable directory row atomically with UUIDv7 IDs, and
    // a second unused address reuses the newly created company.
    let (first, created_company) = repo
        .create_contact_with_domain_company(
            &team,
            NewDomainContact {
                domain: "untracked.example.com",
                company_name: "untracked.example.com",
                email: "unused@untracked.example.com",
                contact_name: "Unused Contact",
                now,
                actor: Some(teammate),
            },
        )
        .await?;
    assert!(created_company);
    assert_eq!(first.id.get_version_num(), 7);
    let company_id = first.company_id.expect("company created");
    assert_eq!(company_id.get_version_num(), 7);
    let pending_directory: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_domain_directory WHERE domain = 'untracked.example.com' AND enriched_at IS NULL",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(pending_directory, 1);

    let (second, created_again) = repo
        .create_contact_with_domain_company(
            &team,
            NewDomainContact {
                domain: "untracked.example.com",
                company_name: "untracked.example.com",
                email: "second@untracked.example.com",
                contact_name: "Second Contact",
                now,
                actor: Some(teammate),
            },
        )
        .await?;
    assert!(!created_again);
    assert_eq!(second.id.get_version_num(), 7);
    assert_eq!(second.company_id, Some(company_id));

    // Concurrent CRM-access revocation while waiting on the privacy/domain lock
    // or while holding `FOR UPDATE` on `team_user` is caught inside the
    // transaction before commit and leaves zero company, contact, or directory rows.
    let mut member_lock_tx = pool.begin().await?;
    sqlx::query("SELECT 1 FROM team_user WHERE team_id = $1 AND user_id = $2 FOR UPDATE")
        .bind(team)
        .bind(teammate)
        .execute(&mut *member_lock_tx)
        .await?;
    sqlx::query("UPDATE team_user SET crm_access = FALSE WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(teammate)
        .execute(&mut *member_lock_tx)
        .await?;

    let member_lock_reached = std::sync::Arc::new(tokio::sync::Notify::new());
    let repo_for_task = CompaniesRepositoryImpl::new(pool.clone())
        .with_before_member_lock(member_lock_reached.clone());
    let create_task = tokio::spawn(async move {
        repo_for_task
            .create_contact_with_domain_company(
                &team,
                NewDomainContact {
                    domain: "revoked-race.example.com",
                    company_name: "revoked-race.example.com",
                    email: "person@revoked-race.example.com",
                    contact_name: "Revoked Race",
                    now,
                    actor: Some(teammate),
                },
            )
            .await
    });
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        member_lock_reached.notified(),
    )
    .await
    .expect("writer must reach in-transaction membership check within watchdog");
    member_lock_tx.commit().await?;
    assert!(matches!(create_task.await?, Err(CrmError::AccessDenied)));
    let revoked_domains: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_domains WHERE team_id = $1 AND LOWER(domain) = 'revoked-race.example.com'",
    )
    .bind(team)
    .fetch_one(&pool)
    .await?;
    let revoked_directory: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_domain_directory WHERE LOWER(domain) = 'revoked-race.example.com'",
    )
    .fetch_one(&pool)
    .await?;
    let revoked_contacts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_contacts WHERE team_id = $1 AND LOWER(email) = 'person@revoked-race.example.com'",
    )
    .bind(team)
    .fetch_one(&pool)
    .await?;
    assert_eq!(revoked_domains, 0);
    assert_eq!(revoked_directory, 0);
    assert_eq!(revoked_contacts, 0);

    // Existing-company CSV contact path (`recheck_member_access: true`) enforces
    // the same commit-time `team_user` `FOR SHARE` check and rolls back on revocation.
    sqlx::query("UPDATE team_user SET crm_access = TRUE WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(teammate)
        .execute(&pool)
        .await?;
    let mut existing_co_revoke_tx = pool.begin().await?;
    sqlx::query("SELECT 1 FROM team_user WHERE team_id = $1 AND user_id = $2 FOR UPDATE")
        .bind(team)
        .bind(teammate)
        .execute(&mut *existing_co_revoke_tx)
        .await?;
    sqlx::query("UPDATE team_user SET crm_access = FALSE WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(teammate)
        .execute(&mut *existing_co_revoke_tx)
        .await?;
    let existing_co_notify = std::sync::Arc::new(tokio::sync::Notify::new());
    let repo_for_existing_co = CompaniesRepositoryImpl::new(pool.clone())
        .with_before_member_lock(existing_co_notify.clone());
    let existing_co_task = tokio::spawn(async move {
        repo_for_existing_co
            .create_contact_for_company_with_id(
                ContactCompanyTarget {
                    team_id: team,
                    company_id,
                    include_hidden: false,
                },
                Some("revoked-existing@untracked-ok.example.com"),
                "Revoked Existing Co",
                now,
                ManualCreateOptions {
                    actor: Some(teammate),
                    recheck_member_access: true,
                    ..Default::default()
                },
            )
            .await
    });
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        existing_co_notify.notified(),
    )
    .await
    .expect("existing-company contact writer must reach membership check within watchdog");
    existing_co_revoke_tx.commit().await?;
    assert!(matches!(
        existing_co_task.await?,
        Err(CrmError::AccessDenied)
    ));
    let leaked_existing_co: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_contacts WHERE team_id = $1 AND LOWER(email) = 'revoked-existing@untracked-ok.example.com'",
    )
    .bind(team)
    .fetch_one(&pool)
    .await?;
    assert_eq!(leaked_existing_co, 0);

    sqlx::query("UPDATE team_user SET crm_access = TRUE WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(teammate)
        .execute(&pool)
        .await?;

    // Another member's private company domain is refused as an archived Team
    // company's is, never naming the private holder.
    let private_co = insert_company(&pool, team, true, &["private.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        private_co,
        owner,
    )
    .execute(&pool)
    .await?;
    assert!(matches!(
        repo.create_contact_with_domain_company(
            &team,
            NewDomainContact {
                domain: "private.example.com",
                company_name: "private.example.com",
                email: "outsider@private.example.com",
                contact_name: "Outsider",
                now,
                actor: Some(teammate),
            },
        )
        .await,
        Err(CrmError::CompanyAlreadyExistsForTeam)
    ));

    // Archived private company returns CompanyHidden for the owner; archived Team
    // company returns CompanyAlreadyExistsForTeam.
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        private_co,
    )
    .execute(&pool)
    .await?;
    assert!(matches!(
        repo.create_contact_with_domain_company(
            &team,
            NewDomainContact {
                domain: "private.example.com",
                company_name: "private.example.com",
                email: "owner-new@private.example.com",
                contact_name: "Owner New",
                now,
                actor: Some(owner),
            },
        )
        .await,
        Err(CrmError::CompanyHidden)
    ));

    let archived_team = insert_company(&pool, team, true, &["archived-team.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        archived_team,
    )
    .execute(&pool)
    .await?;
    assert!(matches!(
        repo.create_contact_with_domain_company(
            &team,
            NewDomainContact {
                domain: "archived-team.example.com",
                company_name: "archived-team.example.com",
                email: "person@archived-team.example.com",
                contact_name: "Archived Team Attempt",
                now,
                actor: Some(teammate),
            },
        )
        .await,
        Err(CrmError::CompanyAlreadyExistsForTeam)
    ));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn crm_scope_precheck_hides_other_members_private_domains_and_contacts(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let teammate = "macro|teammate@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, teammate).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());

    let team_company = insert_company(&pool, team, true, &["team.example.com"]).await?;
    let _team_contact = insert_contact(&pool, team_company, "visible@team.example.com").await?;

    let private_active = insert_company(&pool, team, true, &["priv-active.example.com"]).await?;
    let private_archived =
        insert_company(&pool, team, false, &["priv-archived.example.com"]).await?;
    for (id, hidden) in [(private_active, false), (private_archived, true)] {
        sqlx::query(
            "UPDATE crm_companies SET visibility = 'private', user_id = $2, hidden = $3 WHERE id = $1",
        )
        .bind(id)
        .bind(owner)
        .bind(hidden)
        .execute(&pool)
        .await?;
    }
    let _private_child =
        insert_contact(&pool, private_active, "child@priv-active.example.com").await?;

    let solo_active = Uuid::now_v7();
    let solo_archived = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_contacts (id, team_id, email, visibility, user_id, hidden, first_interaction, last_interaction) VALUES ($1, $3, 'solo@personal.example.com', 'private', $4, FALSE, now(), now()), ($2, $3, 'archived-solo@personal.example.com', 'private', $4, TRUE, now(), now())",
    )
    .bind(solo_active)
    .bind(solo_archived)
    .bind(team)
    .bind(owner)
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO crm_contact_emails (contact_id, email) VALUES ($1, 'solo-alias@team.example.com')")
        .bind(solo_active)
        .execute(&pool)
        .await?;

    let domains = vec![
        "team.example.com".to_owned(),
        "priv-active.example.com".to_owned(),
        "priv-archived.example.com".to_owned(),
    ];
    let addresses = vec![
        "visible@team.example.com".to_owned(),
        "child@priv-active.example.com".to_owned(),
        "solo@personal.example.com".to_owned(),
        "solo-alias@team.example.com".to_owned(),
        "archived-solo@personal.example.com".to_owned(),
    ];

    // Non-owners and actorless team bots receive `exists = false` with cleared
    // flags for every private domain and private contact address (active or
    // archived, primary or alias), eliminating the 3-way read-only oracle.
    for viewer in [Some(teammate), None] {
        let checked = repo
            .crm_scope_precheck_for_viewer(&team, &domains, &addresses, viewer)
            .await?;
        assert!(checked.domains[0].exists);
        for d in &checked.domains[1..] {
            assert!(
                !d.exists && !d.company_hidden && !d.email_sync,
                "private domain leaked to {viewer:?}: {d:?}"
            );
        }
        assert!(checked.addresses[0].exists);
        for a in &checked.addresses[1..] {
            assert!(
                !a.exists && !a.contact_hidden && !a.company_hidden && !a.email_sync,
                "private address leaked to {viewer:?}: {a:?}"
            );
        }
    }

    // The private owner still sees true existence and archive/sync flags.
    let owner_checked = repo
        .crm_scope_precheck_for_viewer(&team, &domains, &addresses, Some(owner))
        .await?;
    assert!(owner_checked.domains.iter().all(|d| d.exists));
    assert!(owner_checked.domains[2].company_hidden);
    assert!(!owner_checked.domains[2].email_sync);
    assert!(owner_checked.addresses.iter().all(|a| a.exists));
    assert!(owner_checked.addresses[4].contact_hidden);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn contact_updates_enforce_private_company_ownership_and_private_domain_and_email_reservations(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::contact_update::ContactFieldUpdate;

    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let teammate = "macro|teammate@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, teammate).await?;
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'owner')")
        .bind(team)
        .bind(owner)
        .execute(&pool)
        .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();

    let private_active = insert_company(&pool, team, true, &["priv-active.example.com"]).await?;
    let private_archived =
        insert_company(&pool, team, true, &["priv-archived.example.com"]).await?;
    for (id, hidden) in [(private_active, false), (private_archived, true)] {
        sqlx::query(
            "UPDATE crm_companies SET visibility = 'private', user_id = $2, hidden = $3 WHERE id = $1",
        )
        .bind(id)
        .bind(owner)
        .bind(hidden)
        .execute(&pool)
        .await?;
    }

    let solo_active = Uuid::now_v7();
    let solo_archived = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_contacts (id, team_id, email, visibility, user_id, hidden, first_interaction, last_interaction) VALUES ($1, $3, 'solo-active@personal.example.com', 'private', $4, FALSE, now(), now()), ($2, $3, 'solo-archived@personal.example.com', 'private', $4, TRUE, now(), now())",
    )
    .bind(solo_active)
    .bind(solo_archived)
    .bind(team)
    .bind(owner)
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO crm_contact_emails (contact_id, email) VALUES ($1, 'priv-alias@open.example.com')")
        .bind(solo_archived)
        .execute(&pool)
        .await?;

    let editable = repo
        .create_contact_for_team_with_id(
            &team,
            Some("editable@open.example.com"),
            "Editable Team Contact",
            now,
            ManualCreateOptions {
                actor: Some(teammate),
                ..Default::default()
            },
        )
        .await?;

    // 1. Linking into another member's active or archived private company
    // returns CompanyNotFoundForTeam (404) for both plain members and admins.
    for include_hidden in [false, true] {
        for target in [private_active, private_archived] {
            assert!(matches!(
                repo.update_contact_for_viewer(
                    &team,
                    &editable.id,
                    &ContactFieldUpdate::Company(target),
                    include_hidden,
                    Some(teammate),
                    false,
                )
                .await,
                Err(CrmError::CompanyNotFoundForTeam)
            ));
        }
    }

    // 2. Setting or adding an email at another member's private company domain
    // is refused as an archived company's domain is, with no holder.
    for update in [
        ContactFieldUpdate::Email("new@priv-active.example.com".into()),
        ContactFieldUpdate::AddEmail("new@priv-archived.example.com".into()),
    ] {
        assert!(matches!(
            repo.update_contact_for_viewer(
                &team,
                &editable.id,
                &update,
                false,
                Some(teammate),
                false
            )
            .await,
            Err(CrmError::CompanyDomainTaken(None))
        ));
    }

    // 3. Setting or adding an email held by another member's active OR archived
    // private contact (primary or alias) always returns uniform 409
    // ContactAlreadyExistsForTeam, never leaking archive state via 400.
    for reserved in [
        "solo-active@personal.example.com",
        "solo-archived@personal.example.com",
        "priv-alias@open.example.com",
    ] {
        assert!(matches!(
            repo.update_contact_for_viewer(
                &team,
                &editable.id,
                &ContactFieldUpdate::AddEmail(reserved.into()),
                false,
                Some(teammate),
                false,
            )
            .await,
            Err(CrmError::ContactAlreadyExistsForTeam)
        ));
    }

    // 4. The private owner can still link and unlink a person they added on
    // their own active private company, and gets CompanyHidden on their own
    // archived one. A person the teammate added stays Team.
    let refused = repo
        .update_contact_for_viewer(
            &team,
            &editable.id,
            &ContactFieldUpdate::Company(private_active),
            false,
            Some(owner),
            true,
        )
        .await;
    assert!(
        matches!(
            refused,
            Err(CrmError::PrivateRecordRefused(
                PrivateRecordEligibility::NoOwnershipEvidence
            ))
        ),
        "{refused:?}"
    );
    let own = repo
        .create_contact_for_team_with_id(
            &team,
            Some("own@open.example.com"),
            "Owner's Team Contact",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        )
        .await?;
    let linked = repo
        .update_contact_for_viewer(
            &team,
            &own.id,
            &ContactFieldUpdate::Company(private_active),
            false,
            Some(owner),
            true,
        )
        .await?;
    assert_eq!(linked.company_id, Some(private_active));
    let unlinked = repo
        .update_contact_for_viewer(
            &team,
            &own.id,
            &ContactFieldUpdate::NoCompany,
            false,
            Some(owner),
            true,
        )
        .await?;
    assert_eq!(unlinked.company_id, None);
    assert!(matches!(
        repo.update_contact_for_viewer(
            &team,
            &own.id,
            &ContactFieldUpdate::Company(private_archived),
            true,
            Some(owner),
            true,
        )
        .await,
        Err(CrmError::CompanyHidden)
    ));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn name_only_contact_create_replay_refuses_concurrent_move_under_private_company(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::companies_repo::ContactWriteGate;
    use std::sync::Arc;
    use std::time::Duration;

    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let teammate = "macro|teammate@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, teammate).await?;

    let private_company =
        insert_company(&pool, team, true, &["private-replay.example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(private_company)
        .bind(owner)
        .execute(&pool)
        .await?;

    let base_repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();
    let replay_id = Uuid::now_v7();
    base_repo
        .create_contact_for_team_with_id(
            &team,
            None,
            "Initially Shared",
            now,
            ManualCreateOptions {
                id: Some(replay_id),
                actor: Some(teammate),
                ..Default::default()
            },
        )
        .await?;

    let gate = Arc::new(ContactWriteGate::default());
    let gated_repo =
        CompaniesRepositoryImpl::new(pool.clone()).with_before_replay_contact_pin(gate.clone());
    let replay_task = tokio::spawn(async move {
        gated_repo
            .create_contact_for_team_with_id(
                &team,
                None,
                "Initially Shared",
                now,
                ManualCreateOptions {
                    id: Some(replay_id),
                    actor: Some(teammate),
                    ..Default::default()
                },
            )
            .await
    });

    tokio::time::timeout(Duration::from_secs(5), gate.entered.notified())
        .await
        .expect("replay should reach contact pin gate");

    // Simulate a concurrent company merge/reassignment moving the contact under
    // `owner`'s private company before replay pins and returns it.
    sqlx::query("UPDATE crm_contacts SET company_id = $2 WHERE id = $1")
        .bind(replay_id)
        .bind(private_company)
        .execute(&pool)
        .await?;
    gate.resume.notify_one();

    let outcome = replay_task.await?;
    assert!(
        matches!(outcome, Err(CrmError::ContactNotFoundForTeam)),
        "replay must not leak a contact moved under another member's private company: {outcome:?}"
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn contact_updates_bound_lock_waits_to_contended_and_recheck_moved_private_parent(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::companies_repo::ContactWriteGate;
    use crm_core::contact_update::ContactFieldUpdate;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let teammate = "macro|teammate@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, teammate).await?;

    let private_company =
        insert_company(&pool, team, true, &["private-parent.example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(private_company)
        .bind(owner)
        .execute(&pool)
        .await?;

    let base_repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();
    let shared_contact = base_repo
        .create_contact_for_team_with_id(
            &team,
            Some("shared@noop-move.example.com"),
            "Shared Contact",
            now,
            ManualCreateOptions {
                actor: Some(teammate),
                ..Default::default()
            },
        )
        .await?;

    // 1. IR-3: A no-op contact edit (same primary email) must recheck the parent
    // of the locked contact and return ContactNotFoundForTeam (404) if the
    // contact moved under another member's private company after the first read.
    let gate = Arc::new(ContactWriteGate::default());
    let gated_repo = CompaniesRepositoryImpl::new(pool.clone())
        .with_after_contact_update_first_read(gate.clone());
    let contact_id = shared_contact.id;
    let noop_task = tokio::spawn(async move {
        gated_repo
            .update_contact_for_viewer(
                &team,
                &contact_id,
                &ContactFieldUpdate::Email("shared@noop-move.example.com".into()),
                false,
                Some(teammate),
                false,
            )
            .await
    });

    tokio::time::timeout(Duration::from_secs(5), gate.entered.notified())
        .await
        .expect("contact update must reach post-first-read gate");

    sqlx::query("UPDATE crm_contacts SET company_id = $2 WHERE id = $1")
        .bind(shared_contact.id)
        .bind(private_company)
        .execute(&pool)
        .await?;
    gate.resume.notify_one();

    let noop_outcome = noop_task.await?;
    assert!(
        matches!(noop_outcome, Err(CrmError::ContactNotFoundForTeam)),
        "no-op contact edit must not return contact moved under private company: {noop_outcome:?}"
    );

    // 2. IR-1: Queued behind an exclusive `crm-email:{team}` holder (such as a
    // 30-60 s Team Trash restore), contact edits bound their lock wait to the 5s
    // `lock_timeout` and map `55P03`/`57014` to `CrmError::Contended` (503)
    // instead of hitting the 15s `statement_timeout` as a 500 `StorageLayerError`.
    let mut email_holder = pool.begin().await?;
    CompaniesRepositoryImpl::lock_email_privacy(&mut email_holder, team, true).await?;
    let started = Instant::now();
    let contended = base_repo
        .update_contact_for_viewer(
            &team,
            &shared_contact.id,
            &ContactFieldUpdate::Email("updated@noop-move.example.com".into()),
            false,
            Some(owner),
            false,
        )
        .await;
    let elapsed = started.elapsed();
    email_holder.rollback().await?;

    assert!(
        matches!(contended, Err(CrmError::Contended)),
        "expected Contended under exclusive crm-email lock, got {contended:?}"
    );
    assert!(
        elapsed < Duration::from_secs(12),
        "contact edit must time out at 5s lock_timeout rather than 15s statement_timeout (elapsed={elapsed:?})"
    );

    // Verify `57014` (`query_canceled`) on a lock wait also maps to `Contended`.
    let mut email_holder2 = pool.begin().await?;
    CompaniesRepositoryImpl::lock_email_privacy(&mut email_holder2, team, true).await?;
    let mut short_stmt_tx = pool.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '50ms'")
        .execute(&mut *short_stmt_tx)
        .await?;
    let canceled = CompaniesRepositoryImpl::lock_email_privacy(&mut short_stmt_tx, team, true)
        .await
        .map_err(crate::companies_repo::contact_update::lock_wait_as_contended);
    let _ = short_stmt_tx.rollback().await;
    email_holder2.rollback().await?;
    assert!(
        matches!(canceled, Err(CrmError::Contended)),
        "57014 lock wait cancellation must map to Contended, got {canceled:?}"
    );

    // Verify `team_exists` `FOR KEY SHARE` wait under a short session
    // `statement_timeout` (preserved by `set_default_statement_timeout`) also
    // maps `57014` to `CrmError::Contended` instead of a 500 `StorageLayerError`.
    let mut team_holder = pool.begin().await?;
    sqlx::query("SELECT 1 FROM team WHERE id = $1 FOR UPDATE")
        .bind(team)
        .execute(&mut *team_holder)
        .await?;
    let short_opts = pool
        .connect_options()
        .as_ref()
        .clone()
        .options([("statement_timeout", "100ms")]);
    let short_pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with(short_opts)
        .await?;
    let short_repo = CompaniesRepositoryImpl::new(short_pool.clone());
    let team_wait_canceled = short_repo
        .update_contact_for_viewer(
            &team,
            &shared_contact.id,
            &ContactFieldUpdate::Email("team-wait@noop-move.example.com".into()),
            false,
            Some(owner),
            false,
        )
        .await;
    short_pool.close().await;
    team_holder.rollback().await?;
    assert!(
        matches!(team_wait_canceled, Err(CrmError::Contended)),
        "team_exists lock wait hitting short statement_timeout must map to Contended, got {team_wait_canceled:?}"
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_scoped_create_rechecks_archive_privilege_under_member_lock(
    pool: PgPool,
) -> anyhow::Result<()> {
    use std::sync::Arc;
    use std::time::Duration;

    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let admin = "macro|demotable-admin@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, admin).await?;
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role, crm_access) VALUES ($1, $2, 'owner', TRUE), ($1, $3, 'admin', TRUE)")
        .bind(team)
        .bind(owner)
        .bind(admin)
        .execute(&pool)
        .await?;

    let active_team = insert_company(&pool, team, true, &["active-role.example.com"]).await?;
    let archived_team = insert_company(&pool, team, true, &["archived-role.example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(archived_team)
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();

    // 1. While still an admin, both fresh creation and replay under the archived
    // Team company succeed when `recheck_member_access` is enabled.
    let prior_archived_id = Uuid::now_v7();
    let created_as_admin = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: archived_team,
                include_hidden: true,
            },
            Some("before-demotion@archived-role.example.com"),
            "Before Demotion",
            now,
            ManualCreateOptions {
                id: Some(prior_archived_id),
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await?;
    assert!(created_as_admin.hidden);
    let replayed_as_admin = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: archived_team,
                include_hidden: true,
            },
            Some("before-demotion@archived-role.example.com"),
            "Before Demotion",
            now,
            ManualCreateOptions {
                id: Some(prior_archived_id),
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(replayed_as_admin.id, prior_archived_id);

    // Also seed an archived contact under `active_team` so replay archive
    // checks cover hidden contacts under active parents too.
    let archived_child_id = Uuid::now_v7();
    repo.create_contact_for_company_with_id(
        ContactCompanyTarget {
            team_id: team,
            company_id: active_team,
            include_hidden: true,
        },
        Some("archived-child@active-role.example.com"),
        "Archived Child",
        now,
        ManualCreateOptions {
            id: Some(archived_child_id),
            actor: Some(admin),
            recheck_member_access: true,
            ..Default::default()
        },
    )
    .await?;
    sqlx::query("UPDATE crm_contacts SET hidden = TRUE WHERE id = $1")
        .bind(archived_child_id)
        .execute(&pool)
        .await?;

    // 2. Concurrent demotion from `admin` to `member` (keeping `crm_access = TRUE`)
    // after the receipt supplied `include_hidden = true` rolls back the archived
    // insert with `CompanyNotFoundForTeam`.
    let mut demote_tx = pool.begin().await?;
    sqlx::query("SELECT 1 FROM team_user WHERE team_id = $1 AND user_id = $2 FOR UPDATE")
        .bind(team)
        .bind(admin)
        .execute(&mut *demote_tx)
        .await?;
    sqlx::query("UPDATE team_user SET team_role = 'member' WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(admin)
        .execute(&mut *demote_tx)
        .await?;

    let member_lock_notify = Arc::new(tokio::sync::Notify::new());
    let gated_repo = CompaniesRepositoryImpl::new(pool.clone())
        .with_before_member_lock(member_lock_notify.clone());
    let demoted_insert = tokio::spawn(async move {
        gated_repo
            .create_contact_for_company_with_id(
                ContactCompanyTarget {
                    team_id: team,
                    company_id: archived_team,
                    include_hidden: true,
                },
                Some("after-demotion@archived-role.example.com"),
                "After Demotion",
                now,
                ManualCreateOptions {
                    actor: Some(admin),
                    recheck_member_access: true,
                    ..Default::default()
                },
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(5), member_lock_notify.notified())
        .await
        .expect("demoted admin writer must reach member lock within watchdog");
    demote_tx.commit().await?;

    assert!(
        matches!(demoted_insert.await?, Err(CrmError::CompanyNotFoundForTeam)),
        "demoted member must not commit a contact under an archived company"
    );
    let leaked: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_contacts WHERE company_id = $1 AND LOWER(email) = 'after-demotion@archived-role.example.com'",
    )
    .bind(archived_team)
    .fetch_one(&pool)
    .await?;
    assert_eq!(leaked, 0);

    // Replays targeting archived companies or archived contacts with a stale
    // `include_hidden = true` receipt are also refused after demotion.
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: archived_team,
                include_hidden: true,
            },
            Some("before-demotion@archived-role.example.com"),
            "Before Demotion",
            now,
            ManualCreateOptions {
                id: Some(prior_archived_id),
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::CompanyNotFoundForTeam)
    ));
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: active_team,
                include_hidden: true,
            },
            Some("archived-child@active-role.example.com"),
            "Archived Child",
            now,
            ManualCreateOptions {
                id: Some(archived_child_id),
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::ContactNotFoundForTeam)
    ));

    // 3. Ordinary CRM access remains sufficient for active companies and active
    // replays even when the stale receipt carried `include_hidden = true`.
    let active_contact_id = Uuid::now_v7();
    let active_created = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: active_team,
                include_hidden: true,
            },
            Some("active-member@active-role.example.com"),
            "Active Member Contact",
            now,
            ManualCreateOptions {
                id: Some(active_contact_id),
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(active_created.id, active_contact_id);
    let active_replayed = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: active_team,
                include_hidden: true,
            },
            Some("active-member@active-role.example.com"),
            "Active Member Contact",
            now,
            ManualCreateOptions {
                id: Some(active_contact_id),
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(active_replayed.id, active_contact_id);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn marked_import_rechecks_archive_privilege_under_member_lock(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::import_requests::{ImportMark, ImportRecordKind, ImportRequest};
    use std::sync::Arc;
    use std::time::Duration;

    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let admin = "macro|import-admin@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, admin).await?;
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role, crm_access) VALUES ($1, $2, 'owner', TRUE), ($1, $3, 'admin', TRUE)")
        .bind(team)
        .bind(owner)
        .bind(admin)
        .execute(&pool)
        .await?;

    let active_team =
        insert_company(&pool, team, true, &["active-import-role.example.com"]).await?;
    let archived_team =
        insert_company(&pool, team, true, &["archived-import-role.example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(archived_team)
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();

    // 1. Live demotion from `admin` to `member` (keeping `crm_access = TRUE`)
    // before `mark_import` locks `team_user` must reject an `ImportMark` write
    // targeting `archived_team` (`recheck_member_access = false`) and leave
    // neither the contact nor a `made` receipt.
    let archived_req = ImportRequest {
        team_id: team,
        id: Uuid::now_v7(),
    };
    let archived_res = repo
        .reserve_import_request(&archived_req, ImportRecordKind::Contact)
        .await?;
    let archived_mark = ImportMark {
        request: archived_req,
        record_id: archived_res.record_id,
        completed: true,
        member: Some(admin.to_owned()),
    };

    let mut demote_tx = pool.begin().await?;
    sqlx::query("SELECT 1 FROM team_user WHERE team_id = $1 AND user_id = $2 FOR UPDATE")
        .bind(team)
        .bind(admin)
        .execute(&mut *demote_tx)
        .await?;
    sqlx::query("UPDATE team_user SET team_role = 'member' WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(admin)
        .execute(&mut *demote_tx)
        .await?;

    let member_lock_notify = Arc::new(tokio::sync::Notify::new());
    let gated_repo = CompaniesRepositoryImpl::new(pool.clone())
        .with_before_member_lock(member_lock_notify.clone());
    let demoted_import = tokio::spawn(async move {
        gated_repo
            .create_contact_for_company_with_id(
                ContactCompanyTarget {
                    team_id: team,
                    company_id: archived_team,
                    include_hidden: true,
                },
                Some("demoted-import@archived-import-role.example.com"),
                "Demoted Import",
                now,
                ManualCreateOptions {
                    id: Some(archived_res.record_id),
                    import: Some(archived_mark),
                    actor: Some(admin),
                    recheck_member_access: false,
                    ..Default::default()
                },
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(5), member_lock_notify.notified())
        .await
        .expect("marked import writer must reach member lock within watchdog");
    demote_tx.commit().await?;

    assert!(
        matches!(demoted_import.await?, Err(CrmError::CompanyNotFoundForTeam)),
        "demoted member must not commit a marked import under an archived company"
    );
    let leaked: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM crm_contacts WHERE id = $1 OR company_id = $2")
            .bind(archived_res.record_id)
            .bind(archived_team)
            .fetch_one(&pool)
            .await?;
    assert_eq!(leaked, 0);
    let receipt_after = repo
        .read_import_request(&archived_req, ImportRecordKind::Contact)
        .await?
        .expect("reserved receipt row must still exist");
    assert!(
        !receipt_after.made,
        "rolled-back marked import must not stamp the receipt made"
    );

    // 2. Ordinary CRM access remains sufficient for an active company on the
    // marked-import path even with a stale `include_hidden = true` receipt.
    let active_req = ImportRequest {
        team_id: team,
        id: Uuid::now_v7(),
    };
    let active_res = repo
        .reserve_import_request(&active_req, ImportRecordKind::Contact)
        .await?;
    let active_imported = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: active_team,
                include_hidden: true,
            },
            Some("member-import@active-import-role.example.com"),
            "Active Import",
            now,
            ManualCreateOptions {
                id: Some(active_res.record_id),
                import: Some(ImportMark {
                    request: active_req,
                    record_id: active_res.record_id,
                    completed: true,
                    member: Some(admin.to_owned()),
                }),
                actor: Some(admin),
                recheck_member_access: false,
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(active_imported.id, active_res.record_id);
    assert!(
        repo.read_import_request(&active_req, ImportRecordKind::Contact)
            .await?
            .expect("active import receipt")
            .made
    );

    // 3. Losing CRM access preserves `AccessDenied` ahead of archive denial,
    // and leaving the team preserves `ImportTeamChanged`.
    sqlx::query("UPDATE team_user SET crm_access = FALSE WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(admin)
        .execute(&pool)
        .await?;
    let denied_req = ImportRequest {
        team_id: team,
        id: Uuid::now_v7(),
    };
    let denied_res = repo
        .reserve_import_request(&denied_req, ImportRecordKind::Contact)
        .await?;
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: archived_team,
                include_hidden: true,
            },
            Some("no-crm@archived-import-role.example.com"),
            "No Crm Import",
            now,
            ManualCreateOptions {
                id: Some(denied_res.record_id),
                import: Some(ImportMark {
                    request: denied_req,
                    record_id: denied_res.record_id,
                    completed: true,
                    member: Some(admin.to_owned()),
                }),
                actor: Some(admin),
                recheck_member_access: false,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::AccessDenied)
    ));

    sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(admin)
        .execute(&pool)
        .await?;
    let gone_req = ImportRequest {
        team_id: team,
        id: Uuid::now_v7(),
    };
    let gone_res = repo
        .reserve_import_request(&gone_req, ImportRecordKind::Contact)
        .await?;
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: archived_team,
                include_hidden: true,
            },
            Some("left-team@archived-import-role.example.com"),
            "Left Team Import",
            now,
            ManualCreateOptions {
                id: Some(gone_res.record_id),
                import: Some(ImportMark {
                    request: gone_req,
                    record_id: gone_res.record_id,
                    completed: true,
                    member: Some(admin.to_owned()),
                }),
                actor: Some(admin),
                recheck_member_access: false,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::ImportTeamChanged)
    ));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn duplicate_email_under_archived_company_checks_archive_role_before_conflict(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::import_requests::{ImportMark, ImportRecordKind, ImportRequest};
    use std::sync::Arc;
    use std::time::Duration;

    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let admin = "macro|dup-admin@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, admin).await?;
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role, crm_access) VALUES ($1, $2, 'owner', TRUE), ($1, $3, 'admin', TRUE)")
        .bind(team)
        .bind(owner)
        .bind(admin)
        .execute(&pool)
        .await?;

    let active_team = insert_company(&pool, team, true, &["active-dup-role.example.com"]).await?;
    let other_contact_id =
        insert_contact(&pool, active_team, "other@active-dup-role.example.com").await?;
    let archived_team =
        insert_company(&pool, team, true, &["archived-dup-role.example.com"]).await?;
    insert_contact(
        &pool,
        archived_team,
        "existing@archived-dup-role.example.com",
    )
    .await?;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(archived_team)
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();

    // 1. Callers who still hold archive access continue to receive the 409
    // duplicate-email conflict (`ContactAlreadyExistsForCompany`).
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: archived_team,
                include_hidden: true,
            },
            Some("existing@archived-dup-role.example.com"),
            "Still Admin Duplicate",
            now,
            ManualCreateOptions {
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::ContactAlreadyExistsForCompany)
    ));

    // 2. If `admin` is demoted to `member` (keeping `crm_access = TRUE`) after
    // authorization, submitting the existing email under `archived_team` must
    // check the current role under `team_user` first and return
    // `CompanyNotFoundForTeam` rather than leaking `ContactAlreadyExistsForCompany`.
    let mut demote_tx = pool.begin().await?;
    sqlx::query("SELECT 1 FROM team_user WHERE team_id = $1 AND user_id = $2 FOR UPDATE")
        .bind(team)
        .bind(admin)
        .execute(&mut *demote_tx)
        .await?;
    sqlx::query("UPDATE team_user SET team_role = 'member' WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(admin)
        .execute(&mut *demote_tx)
        .await?;

    let member_lock_notify = Arc::new(tokio::sync::Notify::new());
    let gated_repo = CompaniesRepositoryImpl::new(pool.clone())
        .with_before_member_lock(member_lock_notify.clone());
    let demoted_dup = tokio::spawn(async move {
        gated_repo
            .create_contact_for_company_with_id(
                ContactCompanyTarget {
                    team_id: team,
                    company_id: archived_team,
                    include_hidden: true,
                },
                Some("existing@archived-dup-role.example.com"),
                "Demoted Duplicate",
                now,
                ManualCreateOptions {
                    actor: Some(admin),
                    recheck_member_access: true,
                    ..Default::default()
                },
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(5), member_lock_notify.notified())
        .await
        .expect("duplicate-email writer must check member lock before returning conflict");
    demote_tx.commit().await?;

    assert!(
        matches!(demoted_dup.await?, Err(CrmError::CompanyNotFoundForTeam)),
        "demoted member must receive CompanyNotFoundForTeam instead of duplicate-email conflict"
    );

    // 3. The marked-import duplicate-email path and cross-company replay ID
    // conflict path also refuse with `CompanyNotFoundForTeam` for the demoted
    // member, while `owner` (retaining archive access) still gets 409.
    let dup_req = ImportRequest {
        team_id: team,
        id: Uuid::now_v7(),
    };
    let dup_res = repo
        .reserve_import_request(&dup_req, ImportRecordKind::Contact)
        .await?;
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: archived_team,
                include_hidden: true,
            },
            Some("existing@archived-dup-role.example.com"),
            "Demoted Marked Duplicate",
            now,
            ManualCreateOptions {
                id: Some(dup_res.record_id),
                import: Some(ImportMark {
                    request: dup_req,
                    record_id: dup_res.record_id,
                    completed: true,
                    member: Some(admin.to_owned()),
                }),
                actor: Some(admin),
                recheck_member_access: false,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::CompanyNotFoundForTeam)
    ));

    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: archived_team,
                include_hidden: true,
            },
            Some("fresh@archived-dup-role.example.com"),
            "Cross Company Replay Demoted",
            now,
            ManualCreateOptions {
                id: Some(other_contact_id),
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::CompanyNotFoundForTeam)
    ));
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: archived_team,
                include_hidden: true,
            },
            Some("fresh@archived-dup-role.example.com"),
            "Cross Company Replay Owner",
            now,
            ManualCreateOptions {
                id: Some(other_contact_id),
                actor: Some(owner),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::ContactAlreadyExistsForCompany)
    ));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn cross_company_replay_rechecks_archived_actual_parent_before_conflict(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::import_requests::{ImportMark, ImportRequest};
    use std::sync::Arc;
    use std::time::Duration;

    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let admin = "macro|parent-archive-admin@example.com";
    seed_team(&pool, team, owner).await?;
    insert_user(&pool, admin).await?;
    sqlx::query(
        "INSERT INTO team_user (team_id, user_id, team_role, crm_access) VALUES ($1, $2, 'owner', TRUE), ($1, $3, 'admin', TRUE)",
    )
    .bind(team)
    .bind(owner)
    .bind(admin)
    .execute(&pool)
    .await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();

    // Reach `ct.hidden = FALSE` under `co.hidden = TRUE` through normal
    // repository operations (`set_company_hidden(true)` followed by
    // `set_contact_hidden(false)`).
    let archived_parent =
        insert_company(&pool, team, true, &["archived-actual-parent.example.com"]).await?;
    let unhidden_child = insert_contact(
        &pool,
        archived_parent,
        "child@archived-actual-parent.example.com",
    )
    .await?;
    repo.set_company_hidden_for_viewer(&team, &archived_parent, true, None)
        .await?;
    repo.set_contact_hidden_for_viewer(&team, &unhidden_child, false, None)
        .await?;

    let (ct_hidden, co_hidden): (bool, bool) = sqlx::query_as(
        "SELECT ct.hidden, co.hidden FROM crm_contacts ct JOIN crm_companies co ON co.id = ct.company_id WHERE ct.id = $1",
    )
    .bind(unhidden_child)
    .fetch_one(&pool)
    .await?;
    assert!(
        !ct_hidden && co_hidden,
        "precondition: contact is unhidden while actual parent company is archived"
    );

    let active_target = insert_company(&pool, team, true, &["active-target.example.com"]).await?;
    let active_other = insert_company(&pool, team, true, &["active-other.example.com"]).await?;
    let active_other_child =
        insert_contact(&pool, active_other, "child@active-other.example.com").await?;

    // 1. While still an admin (`archive_allowed = true`), replaying
    // `unhidden_child` against `active_target` preserves the 409 conflict.
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: active_target,
                include_hidden: true,
            },
            Some("replay@active-target.example.com"),
            "Still Admin Cross Replay",
            now,
            ManualCreateOptions {
                id: Some(unhidden_child),
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::ContactAlreadyExistsForCompany)
    ));

    // 2. If `admin` is demoted to `member` (keeping `crm_access = TRUE`) before
    // the `team_user` lock, a cross-company replay against `active_target`
    // (`company.hidden = false`, `ct.hidden = false`, actual parent
    // `co.hidden = true`) must refuse with `ContactNotFoundForTeam` rather
    // than confirming the archived-parent contact via `ContactAlreadyExistsForCompany`.
    let mut demote_tx = pool.begin().await?;
    sqlx::query("SELECT 1 FROM team_user WHERE team_id = $1 AND user_id = $2 FOR UPDATE")
        .bind(team)
        .bind(admin)
        .execute(&mut *demote_tx)
        .await?;
    sqlx::query("UPDATE team_user SET team_role = 'member' WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(admin)
        .execute(&mut *demote_tx)
        .await?;

    let member_lock_notify = Arc::new(tokio::sync::Notify::new());
    let gated_repo = CompaniesRepositoryImpl::new(pool.clone())
        .with_before_member_lock(member_lock_notify.clone());
    let demoted_replay = tokio::spawn(async move {
        gated_repo
            .create_contact_for_company_with_id(
                ContactCompanyTarget {
                    team_id: team,
                    company_id: active_target,
                    include_hidden: true,
                },
                Some("replay@active-target.example.com"),
                "Demoted Cross Replay",
                now,
                ManualCreateOptions {
                    id: Some(unhidden_child),
                    actor: Some(admin),
                    recheck_member_access: true,
                    ..Default::default()
                },
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(5), member_lock_notify.notified())
        .await
        .expect("cross-company replay must recheck member lock before returning conflict");
    demote_tx.commit().await?;

    let demoted_res = demoted_replay.await?;
    assert!(
        matches!(demoted_res, Err(CrmError::ContactNotFoundForTeam)),
        "demoted member must get ContactNotFoundForTeam on archived-parent replay, got {demoted_res:?}"
    );

    // 3. Marked-import (`recheck_member_access = false`) and plain-member
    // (`include_hidden = false`) replays of `unhidden_child` against
    // `active_target` also return `ContactNotFoundForTeam`.
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: active_target,
                include_hidden: true,
            },
            Some("replay@active-target.example.com"),
            "Demoted Marked Cross Replay",
            now,
            ManualCreateOptions {
                id: Some(unhidden_child),
                import: Some(ImportMark {
                    request: ImportRequest {
                        team_id: team,
                        id: Uuid::now_v7(),
                    },
                    record_id: unhidden_child,
                    completed: true,
                    member: Some(admin.to_owned()),
                }),
                actor: Some(admin),
                recheck_member_access: false,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::ContactNotFoundForTeam)
    ));
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: active_target,
                include_hidden: false,
            },
            Some("replay@active-target.example.com"),
            "Plain Member Cross Replay",
            now,
            ManualCreateOptions {
                id: Some(unhidden_child),
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::ContactNotFoundForTeam)
    ));

    // 4. Control: when neither the contact nor its actual parent nor the target
    // company is archived, the demoted member still gets 409 `ContactAlreadyExistsForCompany`.
    assert!(matches!(
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: active_target,
                include_hidden: true,
            },
            Some("replay@active-target.example.com"),
            "Active Parent Cross Replay",
            now,
            ManualCreateOptions {
                id: Some(active_other_child),
                actor: Some(admin),
                recheck_member_access: true,
                ..Default::default()
            },
        )
        .await,
        Err(CrmError::ContactAlreadyExistsForCompany)
    ));
    Ok(())
}

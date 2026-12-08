use super::helpers::*;
use crate::companies_repo::CompaniesRepositoryImpl;
use chrono::Utc;
use crm_core::companies_repo::{CompaniesRepository, ContactCompanyTarget, ManualCreateOptions};
use crm_core::model::CrmError;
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
        Err(CrmError::CompanyDomainPrivate)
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
                Err(CrmError::CompanyDomainPrivate)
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

    // Refused private alias on an untracked domain must leave zero company/domain/contact rows.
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
    assert_eq!(orphan_domains, 0);
    assert_eq!(orphan_companies, 0);

    // An unused address on that same untracked domain creates both records atomically,
    // and a second unused address reuses the newly created company.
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
    let company_id = first.company_id.expect("company created");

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
    assert_eq!(second.company_id, Some(company_id));

    // Another member's private company domain is refused with CompanyDomainPrivate.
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
        Err(CrmError::CompanyDomainPrivate)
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

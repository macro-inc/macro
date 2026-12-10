use super::helpers::*;
use crate::companies_repo::CompaniesRepositoryImpl;
use chrono::Utc;
use crm_core::companies_repo::{CompaniesRepository, ContactCompanyTarget, ManualCreateOptions};
use crm_core::model::CrmError;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn manual_company_replays_by_record_id(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool);
    let id = Uuid::now_v7();
    let now = Utc::now();
    let (first, replay) = tokio::try_join!(
        repo.create_company_for_team_with_id(
            &team_id,
            Some("example.com"),
            "Company",
            now,
            ManualCreateOptions {
                id: Some(id),
                ..Default::default()
            },
        ),
        repo.create_company_for_team_with_id(
            &team_id,
            Some("example.com"),
            "Company",
            now,
            ManualCreateOptions {
                id: Some(id),
                ..Default::default()
            },
        ),
    )?;
    assert_eq!(first.company.id, id);
    assert_eq!(replay.company.id, id);
    assert_eq!(replay.company.domains.len(), 1);
    assert!(matches!(
        repo.create_company_for_team(&team_id, Some("example.com"), "Company", now)
            .await,
        Err(CrmError::CompanyAlreadyExistsForTeam)
    ));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_company_inserts_company_and_domain(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();
    let record = repo
        .create_company_for_team(&team_id, Some("Acme.example.com"), "Acme", now)
        .await?;

    assert_eq!(record.name.as_deref(), Some("Acme"));
    assert_eq!(record.company.team_id, team_id);
    assert!(!record.company.hidden);
    assert!(record.company.email_sync);
    assert!(record.contacts.is_empty());
    // Domain is stored lowercased.
    assert_eq!(record.company.domains.len(), 1);
    assert_eq!(record.company.domains[0].domain, "acme.example.com");
    // Interaction endpoints are both seeded from `now` (compare at
    // microsecond precision — Postgres truncates nanoseconds).
    assert_eq!(
        record.company.created_at.timestamp_micros(),
        now.timestamp_micros()
    );
    assert_eq!(
        record.company.updated_at.timestamp_micros(),
        now.timestamp_micros()
    );

    assert_eq!(
        count_companies_for_domain(&pool, team_id, "acme.example.com").await?,
        1
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_company_without_domain(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // Several domain-less companies may share a team.
    for name in ["Jane Doe Consulting", "John Smith Studio"] {
        let record = repo
            .create_company_for_team(&team_id, None, name, Utc::now())
            .await?;
        assert_eq!(record.name.as_deref(), Some(name));
        assert_eq!(record.company.team_id, team_id);
        assert!(record.company.domains.is_empty());
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_company_name_overrides_directory_name(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;

    // Directory already resolved a different (global) name for the
    // domain; the team-scoped override must win.
    sqlx::query(
        r#"INSERT INTO crm_domain_directory (domain, name, description)
           VALUES ($1, $2, $3)"#,
    )
    .bind("acme.example.com")
    .bind("Acme Inc. (directory)")
    .bind("Maker of rocket-powered roller skates.")
    .execute(&pool)
    .await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let record = repo
        .create_company_for_team(
            &team_id,
            Some("acme.example.com"),
            "Acme (ours)",
            Utc::now(),
        )
        .await?;

    assert_eq!(record.name.as_deref(), Some("Acme (ours)"));
    // Description still comes from the directory.
    assert_eq!(
        record.description.as_deref(),
        Some("Maker of rocket-powered roller skates.")
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_company_rejects_duplicate_domain(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;
    insert_company(&pool, team_id, true, &["acme.example.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // Case-insensitive: "ACME.example.com" collides with "acme.example.com".
    let err = repo
        .create_company_for_team(&team_id, Some("ACME.example.com"), "Acme", Utc::now())
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::CompanyAlreadyExistsForTeam));

    assert_eq!(
        count_companies_for_domain(&pool, team_id, "acme.example.com").await?,
        1
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_company_allows_same_domain_on_another_team(pool: PgPool) -> anyhow::Result<()> {
    let team_a = Uuid::now_v7();
    let team_b = Uuid::now_v7();
    seed_team(&pool, team_a, "macro|owner-a@example.com").await?;
    seed_team(&pool, team_b, "macro|owner-b@example.com").await?;
    enable_crm_for_team(&pool, team_a).await?;
    enable_crm_for_team(&pool, team_b).await?;
    insert_company(&pool, team_a, true, &["acme.example.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let record = repo
        .create_company_for_team(&team_b, Some("acme.example.com"), "Acme", Utc::now())
        .await?;
    assert_eq!(record.company.team_id, team_b);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_company_is_available_without_email_consent(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    // CRM records are available without a legacy settings row or email consent.

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let company = repo
        .create_company_for_team(&team_id, Some("acme.example.com"), "Acme", Utc::now())
        .await?;
    assert_eq!(company.company.team_id, team_id);

    assert_eq!(
        count_companies_for_domain(&pool, team_id, "acme.example.com").await?,
        1
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn populate_reuses_manually_created_company(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    seed_team(&pool, team_id, owner).await?;
    enable_crm_for_team(&pool, team_id).await?;
    let link_id = insert_email_link(&pool, owner, "owner@example.com").await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let created = repo
        .create_company_for_team(&team_id, Some("acme.example.com"), "Acme", Utc::now())
        .await?;

    // A later populate for the same domain attaches its contact to the
    // manually created company instead of inserting a second one.
    let now = Utc::now();
    consent_to_mailbox(&pool, team_id, link_id).await?;
    insert_interaction(&pool, link_id, "jane@acme.example.com", now, true).await?;
    repo.populate_contact(
        &team_id,
        &link_id,
        "acme.example.com",
        "jane@acme.example.com",
        Some("Jane"),
        now,
        now,
        true,
    )
    .await?;

    assert_eq!(
        count_companies_for_domain(&pool, team_id, "acme.example.com").await?,
        1
    );
    assert_eq!(count_contacts(&pool, created.company.id).await?, 1);

    // The manual name override survives the populate.
    let record = repo
        .get_company_for_team_for_viewer(&team_id, &created.company.id, false, true, None)
        .await?
        .expect("company should be returned");
    assert_eq!(record.name.as_deref(), Some("Acme"));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn soup_listing_uses_name_override(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;

    sqlx::query(r#"INSERT INTO crm_domain_directory (domain, name) VALUES ($1, $2)"#)
        .bind("acme.example.com")
        .bind("Acme Inc. (directory)")
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let created = repo
        .create_company_for_team(
            &team_id,
            Some("acme.example.com"),
            "Acme (ours)",
            Utc::now(),
        )
        .await?;

    let listed = repo
        .list_companies_for_soup_for_viewer(
            &team_id,
            "macro|owner@example.com",
            None,
            &[],
            crm_core::companies_repo::CrmCompanyHiddenFilter::VisibleOnly,
            None,
            crm_core::companies_repo::CrmCompanyListSort::UpdatedAt,
            None,
            10,
        )
        .await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].company.id, created.company.id);
    assert_eq!(listed[0].name.as_deref(), Some("Acme (ours)"));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn name_only_company_accepts_personal_email_without_inference(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::no_op_resolver::NoOpCompanyMetadataResolver;
    use crm_core::service::{CrmService, CrmServiceImpl};
    use entity_access_core::models::MemberTeamRole;

    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let service = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver);
    let access = crate::test_receipts::team::<MemberTeamRole>(team_id);
    let company = service.create_company(&access, "  Acme  ", None).await?;
    assert_eq!(company.name.as_deref(), Some("Acme"));
    assert!(company.company.domains.is_empty());
    assert!(company.description.is_none());

    let contact = repo
        .create_contact_for_company(
            &team_id,
            &company.company.id,
            Some("jane@example.com"),
            "Jane",
            Utc::now(),
            false,
        )
        .await?;
    let loaded = repo
        .get_company_for_team_for_viewer(&team_id, &company.company.id, false, true, None)
        .await?
        .unwrap();
    assert_eq!(loaded.contacts[0].id, contact.id);
    assert!(loaded.company.domains.is_empty());
    assert_eq!(
        sqlx::query_scalar!("SELECT COUNT(*) FROM crm_domain_directory")
            .fetch_one(&pool)
            .await?,
        Some(0)
    );
    assert_eq!(
        sqlx::query_scalar!("SELECT COUNT(*) FROM crm_contact_sources")
            .fetch_one(&pool)
            .await?,
        Some(0)
    );

    // Names are labels, not identity: distinct companies may have the same name.
    let other = service.create_company(&access, "Acme", None).await?;
    assert_ne!(other.company.id, company.company.id);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn name_only_company_does_not_require_contribution(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let company = repo
        .create_company_for_team(&team_id, None, "Acme", Utc::now())
        .await?;
    assert_eq!(company.company.team_id, team_id);
    assert!(company.company.domains.is_empty());
    Ok(())
}

/// A writer that reserved a request before another made its record, and only
/// writes after that record was deleted, does not make it again.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stale_import_writer_does_not_remake_a_deleted_record(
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
    // Both writers read the same unmade reservation.
    let reservation = repo
        .reserve_import_request(&request, ImportRecordKind::Company)
        .await?;
    assert!(!reservation.made);
    let mark = Some(ImportMark {
        request,
        record_id: reservation.record_id,
        completed: true,
        member: None,
    });
    let now = Utc::now();
    repo.create_company_for_team_with_id(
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
        "DELETE FROM crm_companies WHERE id = $1",
        reservation.record_id
    )
    .execute(&pool)
    .await?;

    let stale = repo
        .create_company_for_team_with_id(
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
    let companies = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_companies WHERE id = $1"#,
        reservation.record_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(companies, 0);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn manual_company_replay_cannot_reveal_another_members_private_record(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    seed_team(&pool, team, owner).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let id = Uuid::now_v7();
    repo.create_company_for_team_with_id(
        &team,
        None,
        "[dev-verify] Private replay",
        Utc::now(),
        ManualCreateOptions {
            id: Some(id),
            import: None,
            actor: Some(owner),
            ..Default::default()
        },
    )
    .await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        id,
        owner,
    )
    .execute(&pool)
    .await?;
    for actor in [None, Some("macro|teammate@example.com")] {
        assert!(matches!(
            repo.create_company_for_team_with_id(
                &team,
                None,
                "[dev-verify] Retry",
                Utc::now(),
                ManualCreateOptions {
                    id: Some(id),
                    import: None,
                    actor,
                    ..Default::default()
                },
            )
            .await,
            Err(CrmError::CompanyNotFoundForTeam)
        ));
    }
    let replay = repo
        .create_company_for_team_with_id(
            &team,
            None,
            "[dev-verify] Retry",
            Utc::now(),
            ManualCreateOptions {
                id: Some(id),
                import: None,
                actor: Some(owner),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(replay.company.id, id);
    let creator = sqlx::query_scalar!("SELECT created_by FROM crm_companies WHERE id = $1", id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(creator.as_deref(), Some(owner));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn manual_creation_ignores_email_privacy_lock_and_bounds_private_records_lock(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::companies_repo::NewDomainContact;

    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    seed_team(&pool, team, owner).await?;
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'owner')")
        .bind(team)
        .bind(owner)
        .execute(&pool)
        .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let now = Utc::now();
    let existing = repo
        .create_company_for_team_with_id(
            &team,
            Some("existing.example.com"),
            "[dev-verify] Existing",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        )
        .await?;

    // 1. Holding `crm-email:{team}` exclusively (as Team Trash restores,
    // mailbox teardowns, merges, and policy edits do) must never block or fail
    // manual or CSV record creation when no private-record lock is held.
    let mut email_holder = pool.begin().await?;
    CompaniesRepositoryImpl::lock_email_privacy(&mut email_holder, team, true).await?;
    let (ok_co, ok_team_ct, ok_domain_ct, ok_atomic_ct, ok_company_ct) = tokio::join!(
        repo.create_company_for_team_with_id(
            &team,
            Some("free-co.example.com"),
            "[dev-verify] Free Co",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        ),
        repo.create_contact_for_team_with_id(
            &team,
            Some("free-team@example.com"),
            "[dev-verify] Free Team",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        ),
        repo.create_contact_for_email_domain_with_id(
            &team,
            "free-domain@free-co-2.example.com",
            "[dev-verify] Free Domain",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        ),
        repo.create_contact_with_domain_company(
            &team,
            NewDomainContact {
                domain: "free-atomic.example.com",
                company_name: "free-atomic.example.com",
                email: "free@free-atomic.example.com",
                contact_name: "[dev-verify] Free Atomic",
                now,
                actor: Some(owner),
            },
        ),
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: existing.company.id,
                include_hidden: false,
            },
            Some("free-company@existing.example.com"),
            "[dev-verify] Free Company",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        ),
    );
    email_holder.commit().await?;
    assert!(
        ok_co.is_ok(),
        "create_company under crm-email lock: {ok_co:?}"
    );
    assert!(
        ok_team_ct.is_ok(),
        "create_contact_for_team under crm-email lock: {ok_team_ct:?}"
    );
    assert!(
        ok_domain_ct.is_ok(),
        "create_contact_for_email_domain under crm-email lock: {ok_domain_ct:?}"
    );
    assert!(
        ok_atomic_ct.is_ok(),
        "create_contact_with_domain_company under crm-email lock: {ok_atomic_ct:?}"
    );
    assert!(
        ok_company_ct.is_ok(),
        "create_contact_for_company under crm-email lock: {ok_company_ct:?}"
    );

    // 2. When an exclusive private-record reservation change IS in flight,
    // manual and CSV creations bound their wait to 5s and return `Contended`.
    let mut holder = pool.begin().await?;
    CompaniesRepositoryImpl::lock_private_records(&mut holder, team, true).await?;

    let (company_res, contact_res, domain_contact_res, atomic_res, company_contact_res) = tokio::join!(
        repo.create_company_for_team_with_id(
            &team,
            Some("busy.example.com"),
            "[dev-verify] Busy",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        ),
        repo.create_contact_for_team_with_id(
            &team,
            Some("busy-team@example.com"),
            "[dev-verify] Busy Team",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        ),
        repo.create_contact_for_email_domain_with_id(
            &team,
            "busy-domain@busy.example.com",
            "[dev-verify] Busy Domain",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        ),
        repo.create_contact_with_domain_company(
            &team,
            NewDomainContact {
                domain: "busy-atomic.example.com",
                company_name: "busy-atomic.example.com",
                email: "busy@busy-atomic.example.com",
                contact_name: "[dev-verify] Busy Atomic",
                now,
                actor: Some(owner),
            },
        ),
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: team,
                company_id: existing.company.id,
                include_hidden: false,
            },
            Some("busy-company@existing.example.com"),
            "[dev-verify] Busy Company",
            now,
            ManualCreateOptions {
                actor: Some(owner),
                ..Default::default()
            },
        ),
    );
    holder.commit().await?;

    assert!(
        matches!(company_res, Err(CrmError::Contended)),
        "create_company: {company_res:?}"
    );
    assert!(
        matches!(contact_res, Err(CrmError::Contended)),
        "create_contact_for_team: {contact_res:?}"
    );
    assert!(
        matches!(domain_contact_res, Err(CrmError::Contended)),
        "create_contact_for_email_domain: {domain_contact_res:?}"
    );
    assert!(
        matches!(atomic_res, Err(CrmError::Contended)),
        "create_contact_with_domain_company: {atomic_res:?}"
    );
    assert!(
        matches!(company_contact_res, Err(CrmError::Contended)),
        "create_contact_for_company: {company_contact_res:?}"
    );
    Ok(())
}

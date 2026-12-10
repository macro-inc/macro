use super::helpers::*;
use crate::companies_repo::*;
use crm_core::companies_repo::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_email_sync_disable_preserves_contacts_and_sources(pool: PgPool) -> anyhow::Result<()> {
    // Disabling email_sync only affects read-side visibility /
    // permission checks — it must not touch existing contacts.
    // Populate continues to write while sync is off; visibility is
    // controlled by `hidden`. Teams that want to drop contacts should
    // hide the company.
    let team_id = Uuid::now_v7();
    let owner_id = "macro|owner@test.com";
    seed_team(&pool, team_id, owner_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["acme.com"]).await?;
    let link_id = insert_email_link(&pool, owner_id, "owner@macro.test").await?;
    let alice = insert_contact_with_source(&pool, company_id, "alice@acme.com", link_id).await?;
    let bob = insert_contact_with_source(&pool, company_id, "bob@acme.com", link_id).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_email_sync_for_viewer(&team_id, &company_id, false, None)
        .await?;

    assert_eq!(fetch_email_sync(&pool, company_id).await?, Some(false));
    // Contacts + sources stay put; their hidden state is untouched.
    assert_eq!(count_contacts(&pool, company_id).await?, 2);
    assert_eq!(count_sources_for_company(&pool, company_id).await?, 2);
    assert_eq!(fetch_contact_hidden(&pool, alice).await?, Some(false));
    assert_eq!(fetch_contact_hidden(&pool, bob).await?, Some(false));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_email_sync_enable_preserves_contacts(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let owner_id = "macro|owner@test.com";
    seed_team(&pool, team_id, owner_id).await?;
    // Start disabled with a lingering contact — re-enabling must NOT touch it.
    let company_id = insert_company(&pool, team_id, false, &["acme.com"]).await?;
    let link_id = insert_email_link(&pool, owner_id, "owner@macro.test").await?;
    insert_contact_with_source(&pool, company_id, "alice@acme.com", link_id).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_email_sync_for_viewer(&team_id, &company_id, true, None)
        .await?;

    assert_eq!(fetch_email_sync(&pool, company_id).await?, Some(true));
    assert_eq!(count_contacts(&pool, company_id).await?, 1);
    assert_eq!(count_sources_for_company(&pool, company_id).await?, 1);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_email_sync_returns_not_found_for_unknown_company(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@test.com").await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let result = repo
        .set_email_sync_for_viewer(&team_id, &Uuid::now_v7(), false, None)
        .await;

    assert!(matches!(
        result,
        Err(crm_core::model::CrmError::CompanyNotFoundForTeam)
    ));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_email_sync_isolates_companies_across_teams(pool: PgPool) -> anyhow::Result<()> {
    let team_a = Uuid::now_v7();
    let team_b = Uuid::now_v7();
    let owner_a = "macro|owner_a@test.com";
    let owner_b = "macro|owner_b@test.com";
    seed_team(&pool, team_a, owner_a).await?;
    seed_team(&pool, team_b, owner_b).await?;
    let company_a = insert_company(&pool, team_a, true, &["acme.com"]).await?;
    let link_a = insert_email_link(&pool, owner_a, "a@macro.test").await?;
    insert_contact_with_source(&pool, company_a, "alice@acme.com", link_a).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // team_b mutating team_a's company must fail without touching the row.
    let result = repo
        .set_email_sync_for_viewer(&team_b, &company_a, false, None)
        .await;
    assert!(matches!(
        result,
        Err(crm_core::model::CrmError::CompanyNotFoundForTeam)
    ));

    assert_eq!(fetch_email_sync(&pool, company_a).await?, Some(true));
    assert_eq!(count_contacts(&pool, company_a).await?, 1);
    assert_eq!(count_sources_for_company(&pool, company_a).await?, 1);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_email_sync_disable_handles_multi_domain_company(pool: PgPool) -> anyhow::Result<()> {
    // Multi-domain companies lock each (team, domain) on disable; the
    // flag flips but contacts/sources/domains are preserved.
    let team_id = Uuid::now_v7();
    let owner_id = "macro|owner@test.com";
    seed_team(&pool, team_id, owner_id).await?;
    let company_id =
        insert_company(&pool, team_id, true, &["acme.com", "acme.io", "acme.co"]).await?;
    let link_id = insert_email_link(&pool, owner_id, "owner@macro.test").await?;
    insert_contact_with_source(&pool, company_id, "alice@acme.com", link_id).await?;
    insert_contact_with_source(&pool, company_id, "bob@acme.io", link_id).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_email_sync_for_viewer(&team_id, &company_id, false, None)
        .await?;

    assert_eq!(fetch_email_sync(&pool, company_id).await?, Some(false));
    assert_eq!(count_contacts(&pool, company_id).await?, 2);
    assert_eq!(count_sources_for_company(&pool, company_id).await?, 2);
    // Company + its domain rows survive the disable so future populates short-circuit.
    let (domain_count,): (i64,) =
        sqlx::query_as(r#"SELECT COUNT(*) FROM crm_domains WHERE company_id = $1"#)
            .bind(company_id)
            .fetch_one(&pool)
            .await?;
    assert_eq!(domain_count, 3);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_email_sync_enable_refuses_hidden_company(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let owner_id = "macro|owner@test.com";
    seed_team(&pool, team_id, owner_id).await?;
    let company_id = insert_company(&pool, team_id, false, &["acme.com"]).await?;
    sqlx::query(r#"UPDATE crm_companies SET hidden = TRUE WHERE id = $1"#)
        .bind(company_id)
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let result = repo
        .set_email_sync_for_viewer(&team_id, &company_id, true, None)
        .await;

    assert!(matches!(
        result,
        Err(crm_core::model::CrmError::CompanyHidden)
    ));
    // State must be unchanged.
    assert_eq!(fetch_email_sync(&pool, company_id).await?, Some(false));
    assert_eq!(fetch_company_hidden(&pool, company_id).await?, Some(true));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_email_sync_disable_allowed_on_hidden_company(pool: PgPool) -> anyhow::Result<()> {
    // Disabling sync on an already-hidden, already-disabled company is
    // a no-op-shaped call but must not error — the hidden check only
    // fires on the enable path.
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@test.com").await?;
    let company_id = insert_company(&pool, team_id, false, &["acme.com"]).await?;
    sqlx::query(r#"UPDATE crm_companies SET hidden = TRUE WHERE id = $1"#)
        .bind(company_id)
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_email_sync_for_viewer(&team_id, &company_id, false, None)
        .await?;

    assert_eq!(fetch_email_sync(&pool, company_id).await?, Some(false));
    assert_eq!(fetch_company_hidden(&pool, company_id).await?, Some(true));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn legacy_sync_api_materializes_only_active_domain_blocks(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|user@example.com").await?;
    let active = insert_company(&pool, team, true, &["one.example.com", "two.example.com"]).await?;
    let archived = insert_company(&pool, team, false, &["archived.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        archived
    )
    .execute(&pool)
    .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_email_sync_for_viewer(&team, &active, false, None)
        .await?;
    repo.set_email_sync_for_viewer(&team, &archived, false, None)
        .await?;
    let domains = sqlx::query_scalar!(
        "SELECT domain FROM crm_blocked_domains WHERE team_id = $1 ORDER BY domain",
        team
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(domains, ["one.example.com", "two.example.com"]);
    repo.set_email_sync_for_viewer(&team, &active, true, None)
        .await?;
    assert!(
        sqlx::query_scalar!(
            "SELECT domain FROM crm_blocked_domains WHERE team_id = $1",
            team
        )
        .fetch_all(&pool)
        .await?
        .is_empty()
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn materializing_legacy_domains_preserves_email_exclusions(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|user@example.com";
    seed_team(&pool, team, owner).await?;
    let active =
        insert_company(&pool, team, false, &["one.example.com", "two.example.com"]).await?;
    let archived = insert_company(&pool, team, false, &["archived.example.com"]).await?;
    let no_domains = insert_company(&pool, team, false, &[]).await?;
    insert_company(&pool, team, true, &["enabled.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        archived
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, 'existing.example.com')",
        team
    )
    .execute(&pool)
    .await?;
    let existing_created_at = sqlx::query_scalar!(
        "SELECT created_at FROM crm_blocked_domains WHERE team_id = $1 AND domain = 'existing.example.com'",
        team
    )
    .fetch_one(&pool)
    .await?;
    let link = insert_email_link(&pool, owner, "user@inbox.example.com").await?;
    let personal_contact =
        insert_contact_with_source(&pool, active, "person@personal-provider.test", link).await?;
    // More than one batch for a single company, not only multiple companies.
    sqlx::query!("INSERT INTO crm_domains (company_id, team_id, domain) SELECT $1, $2, 'batch' || n || '.example.com' FROM generate_series(1, 501) n", active, team).execute(&pool).await?;
    let candidates = vec![
        "one.example.com".to_string(),
        "sub.two.example.com".to_string(),
        "archived.example.com".to_string(),
        "existing.example.com".to_string(),
        "enabled.example.com".to_string(),
        "unrelated.test".to_string(),
        "personal-provider.test".to_string(),
    ];
    let before = sqlx::query_scalar!(r#"SELECT crm_email_domain_blocked($1, $2, domain) AS "blocked!" FROM unnest($3::text[]) AS d(domain)"#, team, owner, &candidates).fetch_all(&pool).await?;
    sqlx::raw_sql(include_str!("../../../../../../macro_db/macro_db_client/migrations/20261207222456_crm_materialize_legacy_domain_blocks.sql")).execute(&pool).await?;
    sqlx::raw_sql("CALL crm_materialize_legacy_domain_blocks()")
        .execute(&pool)
        .await?;
    let after = sqlx::query_scalar!(r#"SELECT crm_email_domain_blocked($1, $2, domain) AS "blocked!" FROM unnest($3::text[]) AS d(domain)"#, team, owner, &candidates).fetch_all(&pool).await?;
    assert_eq!(before, after);
    assert_eq!(fetch_email_sync(&pool, active).await?, Some(false));
    assert_eq!(fetch_email_sync(&pool, no_domains).await?, Some(false));
    assert_eq!(
        fetch_contact_hidden(&pool, personal_contact).await?,
        Some(false)
    );
    // The contact-level sync-off veto still applies to personal addresses.
    assert!(sqlx::query_scalar!(r#"SELECT NOT c.email_sync AS "veto!" FROM crm_contacts p JOIN crm_companies c ON c.id = p.company_id WHERE p.id = $1"#, personal_contact).fetch_one(&pool).await?);
    let entries = sqlx::query!(
        "SELECT domain, created_at FROM crm_blocked_domains WHERE team_id = $1 ORDER BY domain",
        team
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(entries.len(), 504);
    assert_eq!(
        entries
            .iter()
            .find(|entry| entry.domain == "existing.example.com")
            .unwrap()
            .created_at,
        existing_created_at
    );
    assert!(
        !entries
            .iter()
            .any(|e| e.domain == "archived.example.com" || e.domain == "enabled.example.com")
    );
    let original: Vec<_> = entries
        .into_iter()
        .map(|e| (e.domain, e.created_at))
        .collect();
    sqlx::raw_sql("CALL crm_materialize_legacy_domain_blocks()")
        .execute(&pool)
        .await?;
    let repeated: Vec<_> = sqlx::query!(
        "SELECT domain, created_at FROM crm_blocked_domains WHERE team_id = $1 ORDER BY domain",
        team
    )
    .fetch_all(&pool)
    .await?
    .into_iter()
    .map(|e| (e.domain, e.created_at))
    .collect();
    assert_eq!(original, repeated);
    Ok(())
}

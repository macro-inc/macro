use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    num::{NonZeroU16, NonZeroUsize},
    os::unix::fs::PermissionsExt as _,
    sync::{Arc, Mutex as StdMutex},
};

use crm_core::{
    company_metadata_resolver::{CompanyMetadataResolver, DomainResolution},
    model::DomainMetadata,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use rootcause::Report;
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

use super::*;
use crate::core::{self, ChangeKind, DryRunOptions, Ended, NamePages as _, NameWriter as _};

/// Inserts a company of a team of its own with `domains` added in order, the
/// first being its primary domain.
async fn company(
    pool: &PgPool,
    custom_name: Option<&str>,
    domains: &[&str],
) -> Result<Uuid, Report> {
    let team = Uuid::now_v7();
    let id = Uuid::now_v7();
    let mut transaction = pool.begin().await?;
    sqlx::raw_sql("SET LOCAL session_replication_role = 'replica'")
        .execute(&mut *transaction)
        .await?;
    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, email_sync, first_interaction, last_interaction, custom_name)
         VALUES ($1, $2, true, now(), now(), $3)",
        id,
        team,
        custom_name,
    )
    .execute(&mut *transaction)
    .await?;
    for (added, domain) in (0_i32..).zip(domains) {
        sqlx::query!(
            "INSERT INTO crm_domains (company_id, team_id, domain, created_at)
             VALUES ($1, $2, $3, now() + make_interval(secs => $4))",
            id,
            team,
            *domain,
            f64::from(added),
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(id)
}

/// Inserts a company whose two domains were added at the same moment, with
/// the given domain ids: the smaller id is its primary domain.
async fn tied_company(pool: &PgPool, domains: [(u128, &str); 2]) -> Result<(), Report> {
    let team = Uuid::now_v7();
    let id = Uuid::now_v7();
    let mut transaction = pool.begin().await?;
    sqlx::raw_sql("SET LOCAL session_replication_role = 'replica'")
        .execute(&mut *transaction)
        .await?;
    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, email_sync, first_interaction, last_interaction)
         VALUES ($1, $2, true, now(), now())",
        id,
        team,
    )
    .execute(&mut *transaction)
    .await?;
    for (domain_id, domain) in domains {
        sqlx::query!(
            "INSERT INTO crm_domains (id, company_id, team_id, domain, created_at)
             VALUES ($1, $2, $3, $4, '2026-01-01T00:00:00Z')",
            Uuid::from_u128(domain_id),
            id,
            team,
            domain,
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// Inserts a directory row; `resolved` rows carry an enrichment time.
async fn directory(
    pool: &PgPool,
    domain: &str,
    name: Option<&str>,
    resolved: bool,
) -> Result<Uuid, Report> {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_domain_directory
             (id, domain, name, description, icon_url, enriched_at, enrichment_attempts, enrichment_attempted_at)
         VALUES ($1, $2, $3, 'About', 'https://icons.example.com/a.png',
                 CASE WHEN $4 THEN now() - interval '30 days' END, 1, now() - interval '30 days')",
        id,
        domain,
        name,
        resolved,
    )
    .execute(pool)
    .await?;
    Ok(id)
}

/// Every stored field a run could change but a name: the directory's other
/// fields and the companies.
async fn other_fields(pool: &PgPool) -> Result<Vec<String>, Report> {
    let directory = sqlx::query!(
        "SELECT id, domain, description, icon_url, enriched_at, enrichment_attempts, enrichment_attempted_at
         FROM crm_domain_directory ORDER BY id"
    )
    .fetch_all(pool)
    .await?;
    let companies =
        sqlx::query!("SELECT id, custom_name, hidden, updated_at FROM crm_companies ORDER BY id")
            .fetch_all(pool)
            .await?;
    Ok(directory
        .iter()
        .map(|row| format!("{row:?}"))
        .chain(companies.iter().map(|row| format!("{row:?}")))
        .collect())
}

async fn names(pool: &PgPool) -> Result<Vec<(Uuid, Option<String>)>, Report> {
    Ok(
        sqlx::query!("SELECT id, name FROM crm_domain_directory ORDER BY id")
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(|row| (row.id, row.name))
            .collect(),
    )
}

/// The directory as seen by the selection: which rows it reads and which not.
async fn seed(pool: &PgPool) -> Result<(), Report> {
    company(pool, None, &["welcome.example.com"]).await?;
    directory(pool, "welcome.example.com", Some("Welcome to Acme"), true).await?;

    company(pool, Some("Bolt Works"), &["custom.example.com"]).await?;
    directory(pool, "custom.example.com", Some("Home | Bolt"), true).await?;

    company(pool, None, &["first.example.com", "second.example.com"]).await?;
    directory(pool, "first.example.com", Some("Cog – Gears for all"), true).await?;
    directory(pool, "second.example.com", Some("Cog Europe"), true).await?;

    company(pool, None, &["pending.example.com"]).await?;
    directory(pool, "pending.example.com", None, false).await?;

    company(pool, None, &["unnamed.example.com"]).await?;
    directory(pool, "unnamed.example.com", None, true).await?;

    directory(pool, "unlinked.example.com", Some("Nobody's | Site"), true).await?;

    company(pool, None, &["shared.example.com"]).await?;
    company(pool, None, &["shared.example.com"]).await?;
    directory(pool, "shared.example.com", Some("Dial – Clocks"), true).await?;

    company(pool, None, &["unresolved.example.com"]).await?;
    directory(
        pool,
        "unresolved.example.com",
        Some("Welcome to Hex"),
        false,
    )
    .await?;

    company(pool, None, &["apollo.example.com"]).await?;
    let apollo = directory(pool, "apollo.example.com", Some("Fern Labs"), true).await?;
    sqlx::query!(
        "UPDATE crm_domain_directory SET apollo_organization_id = 'org-1' WHERE id = $1",
        apollo,
    )
    .execute(pool)
    .await?;

    tied_company(
        pool,
        [
            (2, "tie-later-id.example.com"),
            (1, "tie-earlier-id.example.com"),
        ],
    )
    .await?;
    directory(pool, "tie-later-id.example.com", Some("Gale | Home"), true).await?;
    directory(
        pool,
        "tie-earlier-id.example.com",
        Some("Gale – Sails"),
        true,
    )
    .await?;
    Ok(())
}

const SELECTED: [&str; 4] = [
    "welcome.example.com",
    "first.example.com",
    "shared.example.com",
    "tie-earlier-id.example.com",
];

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn selection_reads_automatic_names_of_primary_domains_once(
    pool: PgPool,
) -> Result<(), Report> {
    seed(&pool).await?;
    let pages = PgNamePages::new(pool);

    let all = pages.page(None, MAX_PAGE).await?;
    assert_eq!(
        all.iter()
            .map(|row| row.domain.as_str())
            .collect::<Vec<_>>(),
        SELECTED
    );
    assert_eq!(
        all.first().map(|row| row.name.as_str()),
        Some("Welcome to Acme")
    );

    let mut paged = Vec::new();
    let mut after = None;
    loop {
        let page = pages.page(after, 1).await?;
        let Some(last) = page.last() else { break };
        after = Some(last.directory_id);
        paged.extend(page);
    }
    assert_eq!(paged, all);
    Ok(())
}

const MAX_PAGE: u16 = 100;

/// Renames every site, so a dry run that could write would change every row.
#[derive(Clone)]
struct RenamesEverything;

impl CompanyMetadataResolver for RenamesEverything {
    async fn resolve(&self, _domain: &str) -> DomainResolution {
        DomainResolution::Resolved(Box::new(DomainMetadata {
            name: Some("Renamed".to_owned()),
            description: Some("Renamed description".to_owned()),
            icon_url: Some("https://icons.example.com/renamed.png".to_owned()),
            ..Default::default()
        }))
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_dry_run_over_its_session_cannot_write(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> Result<(), Report> {
    let pool = pool_options.connect_with(connect_options.clone()).await?;
    seed(&pool).await?;
    let (names_before, before) = (names(&pool).await?, other_fields(&pool).await?);
    let read_only = connect(with_session(connect_options, Mode::DryRun)).await?;
    let plans = tempfile::tempdir()?;
    let path = plans.path().join("plan.jsonl");
    let mut plan = PlanFile::create_anywhere(&path)?;

    let (summary, ended) = core::dry_run(
        &PgNamePages::new(read_only.clone()),
        &RenamesEverything,
        &ResolverRules,
        &mut plan,
        &DryRunOptions {
            after: None,
            batch_size: 2,
            max_batches: None,
            concurrency: NonZeroUsize::new(2).unwrap_or(NonZeroUsize::MIN),
            per_second: NonZeroU16::new(50).unwrap_or(NonZeroU16::MIN),
            sample_size: 10,
        },
        std::future::pending(),
    )
    .await;
    drop(plan);

    assert_eq!(ended, Ended::Success);
    assert_eq!((summary.selected, summary.would_change), (4, 4));
    assert_eq!(names(&pool).await?, names_before);
    assert_eq!(other_fields(&pool).await?, before);

    let mut planned = read_plans(std::slice::from_ref(&path))?;
    planned.sort_by_key(|row| row.directory_id);
    assert_eq!(
        planned
            .iter()
            .map(|row| row.domain.as_str())
            .collect::<Vec<_>>(),
        SELECTED
    );
    assert!(
        planned
            .iter()
            .all(|row| row.new_name.as_deref() == Some("Renamed") && row.kind == ChangeKind::Other)
    );
    assert_eq!(
        std::fs::metadata(&path)?.permissions().mode() & 0o777,
        0o600
    );

    let refused = sqlx::query!("UPDATE crm_domain_directory SET name = 'Written'")
        .execute(&read_only)
        .await
        .expect_err("the dry-run session refuses writes");
    assert_eq!(
        refused
            .as_database_error()
            .and_then(|error| error.code())
            .as_deref(),
        Some("25006")
    );
    assert_eq!(names(&pool).await?, names_before);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn sessions_bound_each_mode(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> Result<(), Report> {
    let settings = |pool: PgPool| async move {
        sqlx::query!(
            r#"SELECT current_setting('default_transaction_read_only') AS "read_only!",
                      current_setting('statement_timeout') AS "statement!",
                      current_setting('lock_timeout') AS "lock!""#
        )
        .fetch_one(&pool)
        .await
        .map(|row| (row.read_only, row.statement, row.lock))
    };
    let dry_run = pool_options
        .clone()
        .connect_with(with_session(connect_options.clone(), Mode::DryRun))
        .await?;
    assert_eq!(
        settings(dry_run).await?,
        ("on".to_owned(), "1min".to_owned(), "0".to_owned())
    );
    let execute = pool_options
        .connect_with(with_session(connect_options, Mode::Execute))
        .await?;
    assert_eq!(
        settings(execute).await?,
        ("off".to_owned(), "1min".to_owned(), "2s".to_owned())
    );
    Ok(())
}

#[sqlx::test(migrations = false)]
async fn the_pool_never_retires_a_connection_for_its_age_or_idleness(
    _pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> Result<(), Report> {
    let pool = connect(connect_options).await?;

    assert_eq!(pool.options().get_max_lifetime(), None);
    assert_eq!(pool.options().get_idle_timeout(), None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn apply_stores_planned_names_only_where_domain_and_old_name_stand(
    pool: PgPool,
) -> Result<(), Report> {
    company(&pool, None, &["welcome.example.com"]).await?;
    let welcome = directory(&pool, "welcome.example.com", Some("Welcome to Acme"), true).await?;
    let moved = directory(&pool, "moved.example.com", Some("Bolt Renamed Since"), true).await?;
    let tagline = directory(
        &pool,
        "tagline.example.com",
        Some("Cog – Gears for all"),
        true,
    )
    .await?;
    let other_domain = directory(&pool, "other.example.com", Some("Dial | Home"), true).await?;
    let listing = directory(&pool, "listing.example.com", Some("Index of /"), true).await?;
    let named_since = directory(&pool, "parked.example.com", Some("Fern Labs"), true).await?;
    let before = other_fields(&pool).await?;
    let plan = |directory_id, domain: &str, old: &str, new: &str| PlannedChange {
        directory_id,
        domain: domain.to_owned(),
        old_name: old.to_owned(),
        new_name: Some(new.to_owned()),
        kind: core::change_kind(old, new),
    };
    let clear = |directory_id, domain: &str, old: &str| PlannedChange {
        directory_id,
        domain: domain.to_owned(),
        old_name: old.to_owned(),
        new_name: None,
        kind: ChangeKind::Cleared,
    };
    let changes = [
        plan(welcome, "welcome.example.com", "Welcome to Acme", "Acme"),
        plan(moved, "moved.example.com", "Home | Bolt", "Bolt"),
        plan(tagline, "tagline.example.com", "Cog – Gears for all", "Cog"),
        plan(other_domain, "elsewhere.example.com", "Dial | Home", "Dial"),
        plan(Uuid::now_v7(), "gone.example.com", "Gone | Site", "Gone"),
        clear(listing, "listing.example.com", "Index of /"),
        clear(named_since, "parked.example.com", "Default page"),
    ];
    let writer = PgNameWriter::new(pool.clone());

    assert_eq!(
        writer.apply(&changes).await?,
        BatchWrites {
            renamed: 2,
            cleared: 1
        }
    );
    assert_eq!(writer.apply(&changes).await?, BatchWrites::default());

    assert_eq!(
        names(&pool).await?,
        vec![
            (welcome, Some("Acme".to_owned())),
            (moved, Some("Bolt Renamed Since".to_owned())),
            (tagline, Some("Cog".to_owned())),
            (other_domain, Some("Dial | Home".to_owned())),
            (listing, None),
            (named_since, Some("Fern Labs".to_owned())),
        ]
    );
    assert_eq!(other_fields(&pool).await?, before);
    Ok(())
}

#[test]
fn plan_files_round_trip_owner_only_and_never_overwrite() -> Result<(), Report> {
    let plans = tempfile::tempdir()?;
    let path = plans.path().join("plan.jsonl");
    let change = PlannedChange {
        directory_id: Uuid::now_v7(),
        domain: "welcome.example.com".to_owned(),
        old_name: "Welcome to Acme".to_owned(),
        new_name: Some("Acme".to_owned()),
        kind: ChangeKind::LeadingTextCut,
    };
    let cleared = PlannedChange {
        directory_id: Uuid::now_v7(),
        domain: "listing.example.com".to_owned(),
        old_name: "Index of /".to_owned(),
        new_name: None,
        kind: ChangeKind::Cleared,
    };
    let mut plan = PlanFile::create_anywhere(&path)?;
    plan.record(&change)?;
    plan.record(&cleared)?;
    assert_eq!(
        std::fs::read(&path)?.len(),
        0,
        "a page is saved whole or not at all"
    );
    plan.page_done()?;
    drop(plan);

    assert_eq!(
        read_plans(std::slice::from_ref(&path))?,
        vec![change, cleared]
    );
    assert!(
        std::fs::read_to_string(&path)?
            .lines()
            .nth(1)
            .is_some_and(|line| line.contains(r#""newName":null,"kind":"cleared""#))
    );
    assert_eq!(
        std::fs::metadata(&path)?.permissions().mode() & 0o777,
        0o600
    );
    assert!(
        PlanFile::create_anywhere(&path).is_err(),
        "an existing plan is never replaced"
    );

    let broken = plans.path().join("broken.jsonl");
    std::fs::write(&broken, "{\"directoryId\":\"not a uuid\"}\n")?;
    assert!(read_plans(&[broken]).is_err());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_dry_run_refuses_a_primary(pool: PgPool) -> Result<(), Report> {
    assert!(ensure_replica(&pool).await.is_err());
    Ok(())
}

#[test]
fn plan_files_stay_out_of_git_checkouts() -> Result<(), Report> {
    let root = tempfile::tempdir()?;
    let checkout = root.path().join("repo");
    std::fs::create_dir_all(checkout.join(".git"))?;
    std::fs::create_dir_all(checkout.join("notes"))?;

    assert!(PlanFile::check(&checkout.join("notes/plan.jsonl")).is_err());
    assert!(PlanFile::create(&checkout.join("notes/plan.jsonl")).is_err());
    assert!(!checkout.join("notes/plan.jsonl").exists());
    assert!(PlanFile::create(&root.path().join("missing/plan.jsonl")).is_err());
    Ok(())
}

#[test]
fn dry_runs_read_the_replica_of_the_checked_primary() {
    assert_eq!(
        replica_host(
            "macro-db-prod",
            "macro-db-prod.abc123.us-east-1.rds.amazonaws.com"
        )
        .ok(),
        Some("macro-db-prod-read-replica.abc123.us-east-1.rds.amazonaws.com".to_owned())
    );
    assert!(
        replica_host(
            "macro-db-prod",
            "macro-db-prod-read-replica.abc123.us-east-1.rds.amazonaws.com"
        )
        .is_err()
    );
    assert!(
        replica_host(
            "macro-db-prod",
            "macro-db-dev.abc123.us-east-1.rds.amazonaws.com"
        )
        .is_err()
    );
}

#[test]
fn tunnels_need_the_host_mapped_to_loopback_only() {
    let host = "macro-db-prod-read-replica.abc123.us-east-1.rds.amazonaws.com";
    assert!(ensure_tunnel(host, [IpAddr::V4(Ipv4Addr::LOCALHOST)]).is_ok());
    assert!(
        ensure_tunnel(
            host,
            [
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                IpAddr::V6(Ipv6Addr::LOCALHOST)
            ]
        )
        .is_ok()
    );
    assert!(ensure_tunnel(host, []).is_err());
    assert!(
        ensure_tunnel(
            host,
            [
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7))
            ]
        )
        .is_err()
    );
}

#[derive(Clone, Default)]
struct Captured(Arc<StdMutex<Vec<u8>>>);

impl io::Write for Captured {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .map_err(|_| io::Error::other("poisoned"))?
            .extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn logs_keep_this_tool_and_drop_the_fetchers_urls() {
    let captured = Captured::default();
    let writer = captured.clone();
    tracing::subscriber::with_default(
        subscriber(EnvFilter::new("info"), move || writer.clone()),
        || {
            tracing::warn!(target: "unfurl_outbound::http_safety", "upstream request failed for fetched.example.com");
            tracing::info!(target: "unfurl_core::service", "fetched other.example.com");
            tracing::info!(target: "crm_reresolve_company_names_other", "lookalike target");
            tracing::info!(target: "crm_reresolve_company_names::core", "processed page");
            tracing::warn!(target: "crm_outbound::unfurl_resolver", "unfurl failed");
            tracing::debug!(target: "crm_reresolve_company_names::core", "below the level");
        },
    );
    let text = captured
        .0
        .lock()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();

    assert!(text.contains("processed page"), "{text}");
    assert!(text.contains("unfurl failed"), "{text}");
    for hidden in ["example.com", "lookalike", "below the level"] {
        assert!(!text.contains(hidden), "{text}");
    }
}

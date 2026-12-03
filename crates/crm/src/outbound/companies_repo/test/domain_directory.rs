use super::helpers::*;
use crate::domain::auth::CrmTeamReceipt;
use crate::domain::companies_repo::CompaniesRepository;
use crate::domain::company_metadata_resolver::{CompanyMetadataResolver, DomainResolution};
use crate::domain::model::DomainMetadata;
use crate::domain::service::{CrmService, CrmServiceImpl};
use crate::outbound::companies_repo::CompaniesRepositoryImpl;
use crate::outbound::no_op_resolver::NoOpCompanyMetadataResolver;
use chrono::{DateTime, TimeDelta, Utc};
use entity_access::domain::models::MemberTeamRole;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Clone)]
struct FixedResolver(DomainResolution);

impl CompanyMetadataResolver for FixedResolver {
    async fn resolve(&self, _domain: &str) -> DomainResolution {
        self.0.clone()
    }
}

/// `(name, icon_url, enriched_at, enrichment_attempts)` of the domain's
/// directory row.
type DirectoryRow = (Option<String>, Option<String>, Option<DateTime<Utc>>, i16);

async fn fetch_directory(pool: &PgPool, domain: &str) -> sqlx::Result<Option<DirectoryRow>> {
    sqlx::query_as(
        r#"SELECT name, icon_url, enriched_at, enrichment_attempts
           FROM crm_domain_directory WHERE LOWER(domain) = LOWER($1)"#,
    )
    .bind(domain)
    .fetch_optional(pool)
    .await
}

fn acme_metadata() -> DomainMetadata {
    DomainMetadata {
        name: Some("Acme Inc.".to_string()),
        icon_url: Some("https://acme.com/logo.png".to_string()),
        ..Default::default()
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn upsert_fills_pending_entry_but_keeps_resolved_entry(pool: PgPool) -> anyhow::Result<()> {
    let repo = CompaniesRepositoryImpl::new(pool.clone());

    repo.insert_pending_domain("Acme.com").await?;
    let (name, _, enriched_at, _) = fetch_directory(&pool, "acme.com").await?.unwrap();
    assert_eq!(name, None);
    assert_eq!(enriched_at, None);

    repo.upsert_domain_metadata("acme.com", &acme_metadata())
        .await?;
    let (name, icon_url, enriched_at, _) = fetch_directory(&pool, "acme.com").await?.unwrap();
    assert_eq!(name.as_deref(), Some("Acme Inc."));
    assert_eq!(icon_url.as_deref(), Some("https://acme.com/logo.png"));
    assert!(enriched_at.is_some());

    // A resolved entry is first-write-wins: neither a later resolve nor a
    // pending insert replaces it.
    repo.upsert_domain_metadata(
        "acme.com",
        &DomainMetadata {
            name: Some("Other".to_string()),
            ..Default::default()
        },
    )
    .await?;
    repo.insert_pending_domain("acme.com").await?;
    let (name, _, enriched_at, _) = fetch_directory(&pool, "acme.com").await?.unwrap();
    assert_eq!(name.as_deref(), Some("Acme Inc."));
    assert!(enriched_at.is_some());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn claim_pending_domains_is_bounded(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@test.com").await?;
    insert_company(
        &pool,
        team_id,
        true,
        &["acme.com", "globex.com", "exhausted.com"],
    )
    .await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.insert_pending_domain("acme.com").await?;
    // Pending, but no team tracks the domain any more.
    repo.insert_pending_domain("orphan.com").await?;
    repo.upsert_domain_metadata("globex.com", &DomainMetadata::default())
        .await?;
    repo.insert_pending_domain("exhausted.com").await?;
    sqlx::query(
        "UPDATE crm_domain_directory SET enrichment_attempts = 5 WHERE domain = 'exhausted.com'",
    )
    .execute(&pool)
    .await?;

    let retry_cutoff = Utc::now() - TimeDelta::hours(6);
    let claimed = repo.claim_pending_domains(10, 5, retry_cutoff).await?;
    assert_eq!(claimed, vec!["acme.com".to_string()]);
    let (_, _, _, attempts) = fetch_directory(&pool, "acme.com").await?.unwrap();
    assert_eq!(attempts, 1);

    // The fresh attempt holds the entry until the retry gap passes.
    assert!(
        repo.claim_pending_domains(10, 5, retry_cutoff)
            .await?
            .is_empty()
    );
    let after_gap = Utc::now() + TimeDelta::seconds(1);
    assert_eq!(
        repo.claim_pending_domains(10, 5, after_gap).await?,
        vec!["acme.com".to_string()]
    );
    let (_, _, _, attempts) = fetch_directory(&pool, "acme.com").await?.unwrap();
    assert_eq!(attempts, 2);
    Ok(())
}

/// A company created where no resolver is available (DSS, MCP, agent tools)
/// leaves a pending entry instead of a permanent empty one, and the
/// enrichment worker later fills it for every team tracking the domain —
/// without touching a team's own name for the company.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn manual_company_is_enriched_later_and_keeps_team_names(pool: PgPool) -> anyhow::Result<()> {
    let team_a = Uuid::now_v7();
    let team_b = Uuid::now_v7();
    seed_team(&pool, team_a, "macro|owner-a@test.com").await?;
    seed_team(&pool, team_b, "macro|owner-b@test.com").await?;
    enable_crm_for_team(&pool, team_a).await?;
    enable_crm_for_team(&pool, team_b).await?;

    let manual = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    );
    let renamed = manual
        .create_company(
            &CrmTeamReceipt::<MemberTeamRole>::dangerously_internal(team_a),
            "Acme (ours)",
            Some("acme.com"),
        )
        .await?;
    let unnamed = insert_company(&pool, team_b, true, &["acme.com"]).await?;
    let (name, _, enriched_at, _) = fetch_directory(&pool, "acme.com").await?.unwrap();
    assert_eq!(name, None);
    assert_eq!(enriched_at, None);

    let unavailable = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        FixedResolver(DomainResolution::Unavailable),
    );
    assert_eq!(unavailable.enrich_pending_domains().await?, 1);
    let (_, _, enriched_at, attempts) = fetch_directory(&pool, "acme.com").await?.unwrap();
    assert_eq!(enriched_at, None);
    assert_eq!(attempts, 1);

    sqlx::query("UPDATE crm_domain_directory SET enrichment_attempted_at = NULL")
        .execute(&pool)
        .await?;
    let worker = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        FixedResolver(DomainResolution::Resolved(Box::new(acme_metadata()))),
    );
    assert_eq!(worker.enrich_pending_domains().await?, 1);
    assert_eq!(worker.enrich_pending_domains().await?, 0);

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let team_a_company = repo
        .get_company_for_team(&team_a, &renamed.company.id, false, true)
        .await?
        .unwrap();
    assert_eq!(team_a_company.name.as_deref(), Some("Acme (ours)"));
    let team_b_company = repo
        .get_company_for_team(&team_b, &unnamed, false, true)
        .await?
        .unwrap();
    assert_eq!(team_b_company.name.as_deref(), Some("Acme Inc."));
    let (_, icon_url, enriched_at, _) = fetch_directory(&pool, "acme.com").await?.unwrap();
    assert_eq!(icon_url.as_deref(), Some("https://acme.com/logo.png"));
    assert!(enriched_at.is_some());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn positive_directory_write_queues_once_but_negative_and_raw_do_not(
    pool: PgPool,
) -> anyhow::Result<()> {
    use opentelemetry::trace::{TraceContextExt as _, TracerProvider as _};
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
    use tracing::Instrument;
    use tracing_opentelemetry::OpenTelemetrySpanExt as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let _guard =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(
            tracing_opentelemetry::layer().with_tracer(provider.tracer("crm-enrichment-test")),
        ));
    tracing::callsite::rebuild_interest_cache();
    let origin = tracing::info_span!(parent: None, "crm.test.enrichment_request");
    let origin_trace = origin.context().span().span_context().trace_id();
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.upsert_domain_metadata("negative.com", &DomainMetadata::default())
        .await?;
    repo.upsert_domain_metadata(
        "raw.com",
        &DomainMetadata {
            raw: Some(serde_json::json!({"provider": "nonempty"})),
            ..Default::default()
        },
    )
    .await?;
    repo.upsert_domain_metadata(
        "numeric.com",
        &DomainMetadata {
            estimated_num_employees: Some(0),
            ..Default::default()
        },
    )
    .await?;
    repo.insert_pending_domain("positive.com").await?;
    repo.upsert_domain_metadata("positive.com", &acme_metadata())
        .instrument(origin.clone())
        .await?;
    repo.upsert_domain_metadata("positive.com", &acme_metadata())
        .await?;
    let domains: Vec<String> =
        sqlx::query_scalar("SELECT domain FROM crm_enrichment_activity_outbox ORDER BY domain")
            .fetch_all(&pool)
            .await?;
    assert_eq!(domains, ["numeric.com", "positive.com"]);
    let traceparent: Option<String> = sqlx::query_scalar(
        "SELECT traceparent FROM crm_enrichment_activity_outbox WHERE domain = 'positive.com'",
    )
    .fetch_one(&pool)
    .await?;
    let traceparent = traceparent.expect("the enrichment job retains its upstream trace");
    let job: Uuid = sqlx::query_scalar(
        "SELECT id FROM crm_enrichment_activity_outbox WHERE domain = 'positive.com'",
    )
    .fetch_one(&pool)
    .await?;
    let worker = crate::domain::enrichment_activity::EnrichmentActivityWorker::new(
        crate::outbound::enrichment_activity::PgEnrichmentActivity::new(pool.clone()),
    );
    assert!(worker.process_next_batch().await?);
    assert!(worker.process_next_batch().await?);
    assert!(!worker.process_next_batch().await?);
    provider.force_flush()?;
    let spans = exporter.get_finished_spans()?;
    let batches: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "crm.enrichment_activity.batch")
        .collect();
    assert_eq!(
        batches.len(),
        2,
        "idle polling must not create a batch span"
    );
    let positive = batches
        .iter()
        .find(|span| {
            span.attributes.iter().any(|attribute| {
                attribute.key.as_str() == "job_id" && attribute.value.as_str() == job.to_string()
            })
        })
        .expect("the positive enrichment batch is exported");
    assert_eq!(positive.span_context.trace_id(), origin_trace);
    assert_eq!(
        positive.parent_span_id.to_string(),
        traceparent.split('-').nth(2).unwrap()
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn enrichment_activity_resumes_bounded_company_and_contact_pages(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::domain::enrichment_activity::EnrichmentActivityWorker;
    use crate::outbound::enrichment_activity::PgEnrichmentActivity;
    let team = Uuid::now_v7();
    seed_team(
        &pool,
        team,
        &format!("macro|enrichment-owner@{}", "test.com"),
    )
    .await?;
    let company = insert_company(&pool, team, true, &["sample.com"]).await?;
    // A second team can track the same domain.
    let other_team = Uuid::now_v7();
    seed_team(
        &pool,
        other_team,
        &format!("macro|enrichment-other@{}", "test.com"),
    )
    .await?;
    let other_company = insert_company(&pool, other_team, true, &["sample.com"]).await?;
    for i in 0..252 {
        sqlx::query("INSERT INTO crm_contacts (id, company_id, email, first_interaction, last_interaction) VALUES ($1, $2, $3, now(), now())")
            .bind(Uuid::now_v7()).bind(company).bind(format!("contact-{i}@{}", "sample.com"))
            .execute(&pool).await?;
    }
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.upsert_domain_metadata("sample.com", &acme_metadata())
        .await?;
    let worker = EnrichmentActivityWorker::new(PgEnrichmentActivity::new(pool.clone()));
    let mut previous = 0;
    for _ in 0..6 {
        let progressed = worker.process_next_batch().await?;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM activity_events WHERE action = 'edited' AND entity_id IN (SELECT id::text FROM crm_contacts WHERE company_id = $1 UNION SELECT $1::uuid::text UNION SELECT $2::uuid::text)")
            .bind(company).bind(other_company).fetch_one(&pool).await?;
        assert!(count - previous <= 251);
        previous = count;
        if !progressed {
            break;
        }
    }
    assert_eq!(previous, 254);
    assert!(!worker.process_next_batch().await?);
    let pending: i64 = sqlx::query_scalar("SELECT count(*) FROM crm_enrichment_activity_outbox")
        .fetch_one(&pool)
        .await?;
    assert_eq!(pending, 0);
    Ok(())
}
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn enrichment_activity_never_predates_a_late_recipient(pool: PgPool) -> anyhow::Result<()> {
    use crate::domain::enrichment_activity::EnrichmentActivityWorker;
    use crate::outbound::enrichment_activity::PgEnrichmentActivity;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.upsert_domain_metadata("late.example.com", &acme_metadata())
        .await?;
    sqlx::query("UPDATE crm_enrichment_activity_outbox SET occurred_at = now() - interval '1 day'")
        .execute(&pool)
        .await?;
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@late.example.com").await?;
    let created_after = chrono::Utc::now();
    let company = insert_company(&pool, team, true, &["late.example.com"]).await?;
    let contact = insert_contact(&pool, company, "person@late.example.com").await?;
    let worker = EnrichmentActivityWorker::new(PgEnrichmentActivity::new(pool.clone()));
    assert_eq!(worker.process_batches(4).await?, 2);
    let times: Vec<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("SELECT occurred_at FROM activity_events WHERE entity_id = ANY($1)")
            .bind(vec![company.to_string(), contact.to_string()])
            .fetch_all(&pool)
            .await?;
    assert_eq!(times.len(), 2);
    assert!(times.iter().all(|time| *time >= created_after));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn directory_and_enqueue_roll_back_together(pool: PgPool) -> anyhow::Result<()> {
    sqlx::query("CREATE FUNCTION reject_enrichment_enqueue() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected enqueue failure'; END $$")
        .execute(&pool).await?;
    sqlx::query("CREATE TRIGGER reject_enrichment_enqueue BEFORE INSERT ON crm_enrichment_activity_outbox FOR EACH ROW EXECUTE FUNCTION reject_enrichment_enqueue()")
        .execute(&pool).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    assert!(
        repo.upsert_domain_metadata("failure.com", &acme_metadata())
            .await
            .is_err()
    );
    assert!(fetch_directory(&pool, "failure.com").await?.is_none());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn failed_page_rolls_back_events_and_cursor_and_replay_deduplicates(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::domain::enrichment_activity::EnrichmentActivityWorker;
    use crate::outbound::enrichment_activity::PgEnrichmentActivity;
    let team = Uuid::now_v7();
    seed_team(&pool, team, &format!("macro|resume-owner@{}", "test.com")).await?;
    let company = insert_company(&pool, team, true, &["resume.com"]).await?;
    for i in 0..251 {
        sqlx::query("INSERT INTO crm_contacts (id, company_id, email, first_interaction, last_interaction) VALUES ($1, $2, $3, now(), now())")
            .bind(Uuid::now_v7()).bind(company).bind(format!("contact-{i}@{}", "resume.com"))
            .execute(&pool).await?;
    }
    CompaniesRepositoryImpl::new(pool.clone())
        .upsert_domain_metadata("resume.com", &acme_metadata())
        .await?;
    let worker = EnrichmentActivityWorker::new(PgEnrichmentActivity::new(pool.clone()));
    assert!(worker.process_next_batch().await?);
    let cursor: Uuid =
        sqlx::query_scalar("SELECT contact_cursor FROM crm_enrichment_activity_outbox")
            .fetch_one(&pool)
            .await?;
    assert_ne!(cursor, Uuid::nil());
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM activity_events WHERE entity_type IN ('crm_company', 'crm_contact') AND action = 'edited'")
        .fetch_one(&pool).await?;
    assert_eq!(count, 251);

    sqlx::query("CREATE FUNCTION reject_enrichment_activity() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected activity failure'; END $$")
        .execute(&pool).await?;
    sqlx::query("CREATE TRIGGER reject_enrichment_activity BEFORE INSERT ON activity_events FOR EACH ROW EXECUTE FUNCTION reject_enrichment_activity()")
        .execute(&pool).await?;
    assert!(worker.process_next_batch().await.is_err());
    assert_eq!(
        sqlx::query_scalar::<_, Uuid>("SELECT contact_cursor FROM crm_enrichment_activity_outbox")
            .fetch_one(&pool)
            .await?,
        cursor
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM activity_events WHERE entity_type IN ('crm_company', 'crm_contact') AND action = 'edited'").fetch_one(&pool).await?, count);
    sqlx::query("DROP TRIGGER reject_enrichment_activity ON activity_events")
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE crm_enrichment_activity_outbox SET ready_at = now()")
        .execute(&pool)
        .await?;
    assert!(worker.process_next_batch().await?);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM activity_events WHERE entity_type IN ('crm_company', 'crm_contact') AND action = 'edited'").fetch_one(&pool).await?, 252);

    // Revisit the company from its start as if an earlier cursor update was
    // replayed. Stable IDs make every event insert a no-op on conflict.
    sqlx::query("UPDATE crm_enrichment_activity_outbox SET current_company = NULL, company_cursor = '00000000-0000-0000-0000-000000000000', contact_cursor = '00000000-0000-0000-0000-000000000000'")
        .execute(&pool).await?;
    assert!(worker.process_next_batch().await?);
    assert!(worker.process_next_batch().await?);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM activity_events WHERE entity_type IN ('crm_company', 'crm_contact') AND action = 'edited'").fetch_one(&pool).await?, 252);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn failed_enrichment_job_does_not_block_other_domains(pool: PgPool) -> anyhow::Result<()> {
    use crate::domain::enrichment_activity::EnrichmentActivityWorker;
    use crate::outbound::enrichment_activity::PgEnrichmentActivity;

    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|worker@example.com").await?;
    let blocked = insert_company(&pool, team, true, &["blocked.example.com"]).await?;
    let healthy = insert_company(&pool, team, true, &["healthy.example.com"]).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.upsert_domain_metadata("blocked.example.com", &acme_metadata())
        .await?;
    repo.upsert_domain_metadata("healthy.example.com", &acme_metadata())
        .await?;
    sqlx::query("UPDATE crm_enrichment_activity_outbox SET ready_at = now() - interval '1 day' WHERE domain = 'blocked.example.com'")
        .execute(&pool).await?;
    sqlx::query(&format!("CREATE FUNCTION reject_one_enrichment() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.entity_id = '{blocked}' THEN RAISE EXCEPTION 'injected activity failure'; END IF; RETURN NEW; END $$"))
        .execute(&pool).await?;
    sqlx::query("CREATE TRIGGER reject_one_enrichment BEFORE INSERT ON activity_events FOR EACH ROW EXECUTE FUNCTION reject_one_enrichment()")
        .execute(&pool).await?;
    let worker = EnrichmentActivityWorker::new(PgEnrichmentActivity::new(pool.clone()));
    assert!(worker.process_next_batch().await.is_err());
    assert!(
        worker.process_next_batch().await?,
        "the next domain must not wait for a failing job"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM activity_events WHERE entity_id = $1")
            .bind(healthy.to_string())
            .fetch_one(&pool)
            .await?,
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM activity_events WHERE entity_id = $1")
            .bind(blocked.to_string())
            .fetch_one(&pool)
            .await?,
        0
    );

    sqlx::query("DROP TRIGGER reject_one_enrichment ON activity_events")
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE crm_enrichment_activity_outbox SET ready_at = now() WHERE domain = 'blocked.example.com'")
        .execute(&pool).await?;
    worker.process_batches(8).await?;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM activity_events WHERE entity_id = $1")
            .bind(blocked.to_string())
            .fetch_one(&pool)
            .await?,
        1
    );
    Ok(())
}

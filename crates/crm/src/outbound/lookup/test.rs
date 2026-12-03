mod message_store;

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use super::PgCrmParentReader;
use messages::domain::{
    models::MessageParent,
    ports::{CrmParentFacts, CrmParentReader},
};

const OWNER: &str = "macro|crm-lookup-owner@example.com";

async fn seed_team(pool: &PgPool) -> Uuid {
    let team_id = Uuid::now_v7();
    let macro_user_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
    )
    .bind(macro_user_id)
    .bind(OWNER)
    .bind(format!("stripe_{macro_user_id}"))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#)
        .bind(OWNER)
        .bind(macro_user_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO team (id, name, owner_id) VALUES ($1, 'team', $2)")
        .bind(team_id)
        .bind(OWNER)
        .execute(pool)
        .await
        .unwrap();
    team_id
}

async fn seed_company(
    pool: &PgPool,
    team_id: Uuid,
    custom_name: Option<&str>,
    domains: &[&str],
) -> Uuid {
    let company_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_companies (id, team_id, custom_name, first_interaction, last_interaction)
         VALUES ($1, $2, $3, now(), now())",
    )
    .bind(company_id)
    .bind(team_id)
    .bind(custom_name)
    .execute(pool)
    .await
    .unwrap();
    for (offset, domain) in domains.iter().enumerate() {
        sqlx::query(
            "INSERT INTO crm_domains (company_id, team_id, domain, created_at)
             VALUES ($1, $2, $3, now() + make_interval(secs => $4))",
        )
        .bind(company_id)
        .bind(team_id)
        .bind(*domain)
        .bind(offset as f64)
        .execute(pool)
        .await
        .unwrap();
    }
    company_id
}

async fn seed_contact(pool: &PgPool, company_id: Uuid, email: &str, name: Option<&str>) -> Uuid {
    let contact_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_contacts (id, company_id, email, name, first_interaction, last_interaction)
         VALUES ($1, $2, $3, $4, now(), now())",
    )
    .bind(contact_id)
    .bind(company_id)
    .bind(email)
    .bind(name)
    .execute(pool)
    .await
    .unwrap();
    contact_id
}

async fn read(pool: &PgPool, parent: MessageParent) -> Option<CrmParentFacts> {
    PgCrmParentReader::new(pool.clone())
        .read_crm_parent(&parent)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_name_prefers_custom_then_directory_then_primary_domain(pool: PgPool) {
    let team_id = seed_team(&pool).await;
    sqlx::query(
        "INSERT INTO crm_domain_directory (domain, name)
         VALUES ('custom.test', 'Custom Directory'), ('dir.test', 'Dir Directory')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let custom = seed_company(&pool, team_id, Some("Acme Custom"), &["custom.test"]).await;
    let directory = seed_company(&pool, team_id, None, &["DIR.test", "other.test"]).await;
    let bare = seed_company(&pool, team_id, None, &["first.test", "second.test"]).await;

    let custom = read(&pool, MessageParent::CrmCompany(custom))
        .await
        .unwrap();
    assert_eq!(custom.name, "Acme Custom");
    assert_eq!(custom.team_id, team_id);
    let directory = read(&pool, MessageParent::CrmCompany(directory))
        .await
        .unwrap();
    assert_eq!(directory.name, "Dir Directory");
    let bare_parent = read(&pool, MessageParent::CrmCompany(bare)).await.unwrap();
    assert_eq!(bare_parent.name, "first.test");
    assert_eq!(bare_parent.company_id, Some(bare));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn contact_resolves_its_company_and_falls_back_to_email(pool: PgPool) {
    let team_id = seed_team(&pool).await;
    let company_id = seed_company(&pool, team_id, None, &["acme.test"]).await;
    let named = seed_contact(&pool, company_id, "ada@acme.test", Some("Ada")).await;
    let unnamed = seed_contact(&pool, company_id, "bob@acme.test", Some("")).await;

    let named = read(&pool, MessageParent::CrmContact(named)).await.unwrap();
    assert_eq!(
        named,
        CrmParentFacts {
            team_id,
            company_id: Some(company_id),
            name: "Ada".into(),
        }
    );
    let unnamed = read(&pool, MessageParent::CrmContact(unnamed))
        .await
        .unwrap();
    assert_eq!(unnamed.name, "bob@acme.test");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleted_records_are_absent(pool: PgPool) {
    let team_id = seed_team(&pool).await;
    let company_id = seed_company(&pool, team_id, None, &["gone.test"]).await;
    let contact_id = seed_contact(&pool, company_id, "gone@gone.test", None).await;
    sqlx::query("DELETE FROM crm_companies WHERE id = $1")
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();

    assert!(
        read(&pool, MessageParent::CrmCompany(company_id))
            .await
            .is_none()
    );
    assert!(
        read(&pool, MessageParent::CrmContact(contact_id))
            .await
            .is_none()
    );
    assert!(
        read(&pool, MessageParent::CrmCompany(Uuid::now_v7()))
            .await
            .is_none()
    );
}

#[cfg(feature = "calendar_activity")]
#[test]
fn calendar_meeting_record_activity_is_stable_and_content_free() {
    let meeting = "provider-meeting-uid";
    let team = Uuid::now_v7();
    let record = Uuid::now_v7();
    let source =
        crate::domain::calendar_activity::meeting_record_source(meeting, team, "company", record);
    assert_eq!(
        source,
        crate::domain::calendar_activity::meeting_record_source(meeting, team, "company", record)
    );
    assert_ne!(
        source,
        crate::domain::calendar_activity::meeting_record_source(meeting, team, "contact", record)
    );
    assert_ne!(source.to_string(), meeting);
}

#[cfg(feature = "calendar_activity")]
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn calendar_topic_receipt_survives_replay_and_unknown_meeting_is_finished(pool: PgPool) {
    use opentelemetry::trace::{TraceContextExt as _, TracerProvider as _};
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
    use tracing::Instrument;
    use tracing::instrument::WithSubscriber as _;
    use tracing_opentelemetry::OpenTelemetrySpanExt as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::registry()
            .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("crm-queue-test"))),
    );
    tracing::callsite::rebuild_interest_cache();
    let origin = tracing::info_span!(parent: None, "crm.test.calendar_receipt");
    let origin_trace = origin.context().span().span_context().trace_id();
    let store = crate::outbound::calendar_activity::PgCalendarActivity::new(
        pool.clone(),
        calendar_events::outbound::pg_team::PgCalendarTeamRepository::new(pool.clone()),
    );
    let event = Uuid::now_v7();
    store
        .enqueue(event, OWNER)
        .instrument(origin.clone())
        .await
        .unwrap();
    store
        .enqueue(event, OWNER)
        .instrument(origin.clone())
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_calendar_activity_pending WHERE event_id = $1",
    )
    .bind(event)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
    let traceparent: Option<String> = sqlx::query_scalar(
        "SELECT traceparent FROM crm_calendar_activity_pending WHERE event_id = $1",
    )
    .bind(event)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        traceparent.is_some(),
        "the receipt retains its upstream trace"
    );
    store
        .enqueue(event, OWNER)
        .with_subscriber(tracing::subscriber::NoSubscriber::default())
        .await
        .unwrap();
    let replay_parent: Option<String> = sqlx::query_scalar(
        "SELECT traceparent FROM crm_calendar_activity_pending WHERE event_id = $1",
    )
    .bind(event)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        replay_parent, traceparent,
        "an untraced replay retains the known upstream trace"
    );
    assert!(store.process_next().await.unwrap());
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_calendar_activity_pending WHERE event_id = $1",
    )
    .bind(event)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 0);
    assert!(!store.process_next().await.unwrap());
    provider.force_flush().unwrap();
    let spans = exporter.get_finished_spans().unwrap();
    let receipts: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "crm.calendar_activity.enqueue")
        .collect();
    let batches: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "crm.calendar_activity.batch")
        .collect();
    assert_eq!(receipts.len(), 2);
    assert_eq!(
        batches.len(),
        1,
        "idle polling must not create a batch span"
    );
    assert_eq!(batches[0].span_context.trace_id(), origin_trace);
    assert_eq!(
        batches[0].parent_span_id,
        receipts[1].span_context.span_id()
    );
}

#[cfg(feature = "calendar_activity")]
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn calendar_activity_retries_first_sync_and_replay_without_private_metadata(pool: PgPool) {
    let team = seed_team(&pool).await;
    sqlx::query("INSERT INTO team_user(user_id,team_id,team_role) VALUES ($1,$2,'owner')")
        .bind(OWNER)
        .bind(team)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO calendar_team_sharing(user_id,sharing) VALUES ($1,'all')")
        .bind(OWNER)
        .execute(&pool)
        .await
        .unwrap();
    let company = seed_company(&pool, team, None, &["buyer.test"]).await;
    let contact = seed_contact(&pool, company, "person@buyer.test", None).await;
    let link = Uuid::now_v7();
    let account = Uuid::now_v7();
    let calendar = Uuid::now_v7();
    let event = Uuid::now_v7();
    let source = Uuid::now_v7();
    sqlx::query("INSERT INTO email_links(id,macro_id,fusionauth_user_id,email_address,provider) VALUES ($1,$2,$2,'calendar-owner@example.com','GMAIL')")
        .bind(link).bind(OWNER).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO calendar_accounts(id,owner_id,email_link_id,provider,provider_account_id,sync_status) VALUES ($1,$2,$3,'google','test-account','syncing')")
        .bind(account).bind(OWNER).bind(link).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO calendars(id,account_id,provider_calendar_id,name,access_role,synced_at) VALUES ($1,$2,'primary','Primary','owner',now())")
        .bind(calendar).bind(account).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO calendar_events(id,owner_id,source_link_id,ical_uid,canonical_source_kind,starts_at,ends_at) VALUES ($1,$2,$3,'shared-meeting','google',now(),now()+interval '1 hour')")
        .bind(event).bind(OWNER).bind(link).execute(&pool).await.unwrap();
    let start = chrono::Utc::now();
    let time = serde_json::json!({"kind":"timed","startsAt":start,"endsAt":start+chrono::Duration::hours(1)});
    let snapshot = serde_json::json!({
        "event": {
            "id":event,"ownerId":OWNER,"icalUid":"shared-meeting","title":"never store this title",
            "status":"confirmed","visibility":"default","transparency":"opaque","time":time,
            "recurrenceLines":[],"sequence":1,"isReadOnly":false,
            "attendees":[{"email":"person@buyer.test","responseStatus":"accepted","isOrganizer":false,"isOptional":false,"isSelf":false}],
            "createdAt":start,"updatedAt":start
        },
        "overrides":[],
        "occurrences":[{"eventId":event,"occurrenceKey":"first","time":time,"isCancelled":false}]
    });
    sqlx::query("INSERT INTO calendar_event_sources(id,event_id,source_link_id,source_kind,account_id,calendar_id,provider_event_id,source_sequence,source_updated_at,normalized_payload,provider_access_role) VALUES ($1,$2,$3,'google',$4,$5,'provider-shared',1,now(),$6,'owner')")
        .bind(source).bind(event).bind(link).bind(account).bind(calendar).bind(&snapshot).execute(&pool).await.unwrap();
    let store = crate::outbound::calendar_activity::PgCalendarActivity::new(
        pool.clone(),
        calendar_events::outbound::pg_team::PgCalendarTeamRepository::new(pool.clone()),
    );
    store.enqueue(event, OWNER).await.unwrap();
    assert!(store.process_next().await.unwrap());
    let pending: i64 =
        sqlx::query_scalar("SELECT count(*) FROM crm_calendar_activity_pending WHERE event_id=$1")
            .bind(event)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        pending, 1,
        "first-sync meeting must stay durable until certified"
    );
    sqlx::query("UPDATE calendars SET snapshot_normalization_version=1 WHERE id=$1")
        .bind(calendar)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE calendar_accounts SET sync_status='ready',last_synced_at=now() WHERE id=$1",
    )
    .bind(account)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE crm_calendar_activity_pending SET ready_at=now() WHERE event_id=$1")
        .bind(event)
        .execute(&pool)
        .await
        .unwrap();
    assert!(store.process_next().await.unwrap());
    assert!(store.process_next().await.unwrap());
    store.enqueue(event, OWNER).await.unwrap();
    assert!(store.process_next().await.unwrap());
    assert!(store.process_next().await.unwrap());
    for (kind, id) in [("crm_company", company), ("crm_contact", contact)] {
        let rows: Vec<(String, Option<serde_json::Value>)> = sqlx::query_as(
            "SELECT action, action_payload FROM activity_events WHERE entity_type=$1 AND entity_id=$2"
        ).bind(kind).bind(id.to_string()).fetch_all(&pool).await.unwrap();
        assert_eq!(rows, vec![("edited".to_string(), None)]);
    }
    let serialized = sqlx::query_scalar::<_, String>(
        "SELECT row_to_json(activity_events)::text FROM activity_events WHERE entity_id=$1 LIMIT 1",
    )
    .bind(contact.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!serialized.contains("person@buyer.test"));
    assert!(!serialized.contains("never store this title"));
    assert!(!serialized.contains("shared-meeting"));

    let second = Uuid::now_v7();
    let second_source = Uuid::now_v7();
    sqlx::query("INSERT INTO calendar_events(id,owner_id,source_link_id,ical_uid,canonical_source_kind,starts_at,ends_at) VALUES ($1,$2,$3,'second-meeting','google',now(),now()+interval '1 hour')")
        .bind(second).bind(OWNER).bind(link).execute(&pool).await.unwrap();
    let mut second_snapshot = snapshot.clone();
    second_snapshot["event"]["id"] = serde_json::json!(second);
    second_snapshot["event"]["icalUid"] = serde_json::json!("second-meeting");
    second_snapshot["event"]["visibility"] = serde_json::json!("private");
    second_snapshot["occurrences"][0]["eventId"] = serde_json::json!(second);
    sqlx::query("INSERT INTO calendar_event_sources(id,event_id,source_link_id,source_kind,account_id,calendar_id,provider_event_id,source_sequence,source_updated_at,normalized_payload,provider_access_role) VALUES ($1,$2,$3,'google',$4,$5,'provider-second',1,now(),$6,'owner')")
        .bind(second_source).bind(second).bind(link).bind(account).bind(calendar)
        .bind(&second_snapshot).execute(&pool).await.unwrap();
    store.enqueue(second, OWNER).await.unwrap();
    assert!(store.process_next().await.unwrap());
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM activity_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 2, "private source adds no activity");
    let private_pending: i64 =
        sqlx::query_scalar("SELECT count(*) FROM crm_calendar_activity_pending WHERE event_id=$1")
            .bind(second)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(private_pending, 0, "private receipt finishes");

    // A full raw page can be invisible; later visible matches must still be reached.
    sqlx::query("WITH hidden AS (INSERT INTO crm_companies(id,team_id,hidden,first_interaction,last_interaction) SELECT ('00000000-0000-0000-0000-' || lpad(n::text,12,'0'))::uuid,$1,true,now(),now() FROM generate_series(1,130) n RETURNING id) INSERT INTO crm_contacts(id,company_id,team_id,email,first_interaction,last_interaction) SELECT id,id,$1,'person@buyer.test',now(),now() FROM hidden")
        .bind(team).execute(&pool).await.unwrap();
    // A single attendee can link many distinct contacts, so the work must
    // continue across bounded pages instead of dropping the overflow.
    sqlx::query("WITH companies AS (INSERT INTO crm_companies(team_id,first_interaction,last_interaction) SELECT $1,now(),now() FROM generate_series(1,300) RETURNING id) INSERT INTO crm_contacts(company_id,team_id,email,first_interaction,last_interaction) SELECT id,$1,'person@buyer.test',now(),now() FROM companies")
        .bind(team).execute(&pool).await.unwrap();
    // Make an earlier attendee disappear between pages. The next page must
    // still visit the original second attendee, not a shifted list index.
    let person_key = crate::domain::calendar_activity::attendee_source("person@buyer.test");
    let early_email = (0..100)
        .map(|n| format!("early{n}@early.test"))
        .find(|email| crate::domain::calendar_activity::attendee_source(email) < person_key)
        .unwrap();
    let early_company = seed_company(&pool, team, None, &["early.test"]).await;
    let early_contact = seed_contact(&pool, early_company, &early_email, None).await;
    second_snapshot["event"]["attendees"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "email":early_email,"responseStatus":"accepted","isOrganizer":false,
            "isOptional":false,"isSelf":false
        }));
    second_snapshot["event"]["visibility"] = serde_json::json!("default");
    sqlx::query("UPDATE calendar_event_sources SET normalized_payload=$2 WHERE id=$1")
        .bind(second_source)
        .bind(second_snapshot)
        .execute(&pool)
        .await
        .unwrap();
    store.enqueue(second, OWNER).await.unwrap();
    assert!(store.process_next().await.unwrap());
    let (attendee_cursor, record_cursor): (Uuid, Uuid) = sqlx::query_as(
        "SELECT attendee_cursor, record_cursor FROM crm_calendar_activity_pending WHERE event_id=$1",
    )
    .bind(second)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        attendee_cursor,
        crate::domain::calendar_activity::attendee_source(&early_email)
    );
    assert_eq!(record_cursor, Uuid::nil());
    let pending_json: String = sqlx::query_scalar(
        "SELECT row_to_json(crm_calendar_activity_pending)::text FROM crm_calendar_activity_pending WHERE event_id=$1",
    )
    .bind(second)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!pending_json.contains(&early_email));
    assert!(store.process_next().await.unwrap());
    let (attendee_cursor, record_cursor): (Uuid, Uuid) = sqlx::query_as(
        "SELECT attendee_cursor, record_cursor FROM crm_calendar_activity_pending WHERE event_id=$1",
    )
    .bind(second)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(attendee_cursor, person_key);
    assert_ne!(
        record_cursor,
        Uuid::nil(),
        "a partial contact page retains its keyset"
    );
    let member_id = format!("macro|{early_email}");
    let macro_member_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES ($1,$2,$2,$3)",
    )
    .bind(macro_member_id)
    .bind(&member_id)
    .bind(format!("stripe_{macro_member_id}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(r#"INSERT INTO "User"(id,email,macro_user_id) VALUES ($1,$1,$2)"#)
        .bind(&member_id)
        .bind(macro_member_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO team_user(user_id,team_id,team_role) VALUES ($1,$2,'member')")
        .bind(&member_id)
        .bind(team)
        .execute(&pool)
        .await
        .unwrap();
    for _ in 0..5 {
        if !store.process_next().await.unwrap() {
            break;
        }
    }
    let remaining: i64 =
        sqlx::query_scalar("SELECT count(*) FROM crm_calendar_activity_pending WHERE event_id=$1")
            .bind(second)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(remaining, 0, "every page advances the durable cursor");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM activity_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        count, 606,
        "one company and one contact event per match and meeting"
    );
    let early_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM activity_events WHERE entity_type='crm_contact' AND entity_id=$1",
    )
    .bind(early_contact.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(early_count, 1, "membership change does not retract history");

    let busy_event = Uuid::now_v7();
    let busy_source = Uuid::now_v7();
    sqlx::query("INSERT INTO calendar_events(id,owner_id,source_link_id,ical_uid,canonical_source_kind,starts_at,ends_at) VALUES ($1,$2,$3,'busy-meeting','google',now(),now()+interval '1 hour')")
        .bind(busy_event).bind(OWNER).bind(link).execute(&pool).await.unwrap();
    let mut busy_snapshot = snapshot.clone();
    busy_snapshot["event"]["id"] = serde_json::json!(busy_event);
    busy_snapshot["event"]["icalUid"] = serde_json::json!("busy-meeting");
    busy_snapshot["occurrences"][0]["eventId"] = serde_json::json!(busy_event);
    sqlx::query("INSERT INTO calendar_event_sources(id,event_id,source_link_id,source_kind,account_id,calendar_id,provider_event_id,source_sequence,source_updated_at,normalized_payload,provider_access_role) VALUES ($1,$2,$3,'google',$4,$5,'provider-busy',1,now(),$6,'owner')")
        .bind(busy_source).bind(busy_event).bind(link).bind(account).bind(calendar)
        .bind(busy_snapshot).execute(&pool).await.unwrap();
    sqlx::query("UPDATE calendar_team_sharing SET sharing='busy_only' WHERE user_id=$1")
        .bind(OWNER)
        .execute(&pool)
        .await
        .unwrap();
    store.enqueue(busy_event, OWNER).await.unwrap();
    assert!(store.process_next().await.unwrap());
    let after_busy: i64 = sqlx::query_scalar("SELECT count(*) FROM activity_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after_busy, count, "busy-only sharing adds no activity");
    let busy_pending: i64 =
        sqlx::query_scalar("SELECT count(*) FROM crm_calendar_activity_pending WHERE event_id=$1")
            .bind(busy_event)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(busy_pending, 0, "busy receipt finishes");
}

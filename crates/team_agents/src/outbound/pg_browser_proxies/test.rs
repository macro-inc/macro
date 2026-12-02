use chrono::{Duration, SubsecRound};
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;

const TEAM: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);
const ANN: &str = "macro|ann@agents.macro.invalid";
const BEN: &str = "macro|ben@agents.macro.invalid";
const CY: &str = "macro|cy@agents.macro.invalid";
const DAN: &str = "macro|dan@agents.macro.invalid";

const US_1: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0001);
const US_2: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0002);
const US_3: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0003);
const GB_1: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0011);

/// A team with four agent teammates, Ann, Ben, Cy and Dan, all exiting in
/// the United States.
async fn insert_team_and_agents(pool: &PgPool) {
    let admin = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0100);
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, 'admin@example.com', 'admin@example.com', 'cus_admin')
        "#,
        admin,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ('macro|admin@example.com', 'admin@example.com', $1)"#,
        admin,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', 'macro|admin@example.com')",
        TEAM,
    )
    .execute(pool)
    .await
    .unwrap();

    for (index, agent) in [ANN, BEN, CY, DAN].into_iter().enumerate() {
        let macro_user_id =
            Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0200 + index as u128);
        let email = agent.trim_start_matches("macro|");
        sqlx::query!(
            "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
            macro_user_id,
            email,
            format!("cus_{index}"),
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO "User" (id, email, macro_user_id, "isAgent") VALUES ($1, $2, $3, true)"#,
            agent,
            email,
            macro_user_id,
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"
            INSERT INTO team_agents (user_id, team_id, created_by, persona_seed)
            VALUES ($1, $2, 'macro|admin@example.com', '{}')
            "#,
            agent,
            TEAM,
        )
        .execute(pool)
        .await
        .unwrap();
    }
}

fn agent(raw: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(raw).unwrap()
}

fn proxy(id: Uuid, port: u16, country: ProxyCountry) -> StoredProxy {
    StoredProxy {
        id,
        scheme: ProxyScheme::Http,
        host: "203.0.113.7".to_owned(),
        port,
        country,
        credentials: EncryptedProxyCredentials {
            // Many proxies of one provider share a sign-in; the ciphertexts
            // differ only by the proxy they are bound to.
            ciphertext: vec![1, 2, 3],
            kms_key_id: "arn:aws:kms:us-east-1:1:key/proxy".to_owned(),
            encryption_version: 1,
        },
        expires_at: None,
    }
}

async fn newest_events(
    pool: &PgPool,
    agent: &str,
) -> Vec<(String, Option<String>, Option<String>)> {
    sqlx::query!(
        r#"
        SELECT kind, reason, country
        FROM agent_browser_network_events
        WHERE agent_id = $1
        ORDER BY at DESC, id DESC
        "#,
        agent,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.kind, row.reason, row.country))
    .collect()
}

async fn waiting_since(pool: &PgPool, agent: &str) -> Option<DateTime<Utc>> {
    sqlx::query_scalar!(
        "SELECT browser_proxy_waiting_since FROM team_agents WHERE user_id = $1",
        agent,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_oldest_waiter_leases_first_and_the_rest_browse_directly_once(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    store
        .insert(&proxy(US_1, 8001, ProxyCountry::Us))
        .await
        .unwrap();
    // Postgres keeps microseconds.
    let start = Utc::now().trunc_subsecs(6);
    store
        .wait(&agent(BEN), start + Duration::seconds(1))
        .await
        .unwrap();
    store.wait(&agent(ANN), start).await.unwrap();
    // Waiting again keeps the place.
    store
        .wait(&agent(BEN), start + Duration::seconds(5))
        .await
        .unwrap();

    let assigned = store
        .assign_waiting(start + Duration::seconds(6), 10)
        .await
        .unwrap();
    store
        .assign_waiting(start + Duration::seconds(7), 10)
        .await
        .unwrap();

    assert_eq!(assigned, vec![(agent(ANN), US_1)]);
    assert_eq!(store.lease_of(&agent(ANN)).await.unwrap().unwrap().id, US_1);
    assert_eq!(waiting_since(&pool, ANN).await, None);
    assert_eq!(
        waiting_since(&pool, BEN).await,
        Some(start + Duration::seconds(1))
    );
    assert_eq!(
        newest_events(&pool, ANN).await,
        vec![("leased".to_owned(), None, Some("US".to_owned()))]
    );
    assert_eq!(
        newest_events(&pool, BEN).await,
        vec![("direct".to_owned(), Some("pool_empty".to_owned()), None)]
    );
    assert_eq!(
        store.counts().await.unwrap(),
        PoolCounts {
            usable: 1,
            leased: 1,
            bad: 0,
            lapsed: 0,
            waiting: 1,
        }
    );
    assert!(!store.has_free(ProxyCountry::Us).await.unwrap());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_waiter_leases_in_its_country_then_its_last_proxy_then_any(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    store
        .insert(&proxy(US_1, 8001, ProxyCountry::Us))
        .await
        .unwrap();
    store
        .insert(&proxy(US_2, 8002, ProxyCountry::Us))
        .await
        .unwrap();
    store
        .insert(&proxy(GB_1, 8011, ProxyCountry::Gb))
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE team_agents SET browser_proxy_country = 'GB' WHERE user_id = ANY($1)",
        &[ANN.to_owned(), CY.to_owned()],
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE team_agents SET browser_last_proxy_id = $2 WHERE user_id = $1",
        BEN,
        US_2,
    )
    .execute(&pool)
    .await
    .unwrap();
    // Postgres keeps microseconds.
    let start = Utc::now().trunc_subsecs(6);
    store.wait(&agent(ANN), start).await.unwrap();
    store
        .wait(&agent(BEN), start + Duration::seconds(1))
        .await
        .unwrap();
    store
        .wait(&agent(CY), start + Duration::seconds(2))
        .await
        .unwrap();

    let assigned = store
        .assign_waiting(start + Duration::seconds(3), 10)
        .await
        .unwrap();

    assert_eq!(
        assigned,
        vec![(agent(ANN), GB_1), (agent(BEN), US_2), (agent(CY), US_1)]
    );
    assert_eq!(
        newest_events(&pool, CY).await,
        vec![("leased".to_owned(), None, Some("US".to_owned()))]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_assignments_never_share_a_proxy_or_double_an_agent(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    store
        .insert(&proxy(US_1, 8001, ProxyCountry::Us))
        .await
        .unwrap();
    store
        .insert(&proxy(US_2, 8002, ProxyCountry::Us))
        .await
        .unwrap();
    store
        .insert(&proxy(US_3, 8003, ProxyCountry::Us))
        .await
        .unwrap();
    // Postgres keeps microseconds.
    let start = Utc::now().trunc_subsecs(6);
    store.wait(&agent(ANN), start).await.unwrap();
    store
        .wait(&agent(BEN), start + Duration::seconds(1))
        .await
        .unwrap();
    store
        .wait(&agent(CY), start + Duration::seconds(2))
        .await
        .unwrap();
    store
        .wait(&agent(DAN), start + Duration::seconds(3))
        .await
        .unwrap();
    let other = PgBrowserProxyStore::new(pool.clone());

    let (first, second) = tokio::join!(
        store.assign_waiting(start + Duration::seconds(4), 2),
        other.assign_waiting(start + Duration::seconds(4), 2),
    );
    let mut assigned = first.unwrap();
    assigned.extend(second.unwrap());
    // Whatever either call skipped, the next one serves.
    assigned.extend(
        store
            .assign_waiting(start + Duration::seconds(5), 10)
            .await
            .unwrap(),
    );

    let mut proxies: Vec<Uuid> = assigned.iter().map(|(_, proxy)| *proxy).collect();
    proxies.sort();
    assert_eq!(proxies, vec![US_1, US_2, US_3]);
    let mut agents: Vec<String> = assigned
        .iter()
        .map(|(agent, _)| agent.as_ref().to_owned())
        .collect();
    agents.sort();
    agents.dedup();
    assert_eq!(agents.len(), 3);
    let leases = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM agent_browser_proxies WHERE lease_agent_id IS NOT NULL"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(leases, 3);
    assert_eq!(store.counts().await.unwrap().waiting, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_renewal_that_raced_the_stale_sweep_keeps_the_lease(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    store
        .insert(&proxy(US_1, 8001, ProxyCountry::Us))
        .await
        .unwrap();
    // Postgres keeps microseconds.
    let start = Utc::now().trunc_subsecs(6);
    store.wait(&agent(ANN), start).await.unwrap();
    store.assign_waiting(start, 10).await.unwrap();
    let swept = store
        .stale_leases(start + Duration::minutes(20))
        .await
        .unwrap();
    assert_eq!(
        swept,
        vec![Lease {
            agent: agent(ANN),
            proxy_id: US_1,
            renewed_at: sqlx::query_scalar!(
                r#"SELECT lease_renewed_at AS "renewed!" FROM agent_browser_proxies WHERE id = $1"#,
                US_1,
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
        }]
    );

    assert!(
        store
            .renew(&agent(ANN), US_1, start + Duration::minutes(19))
            .await
            .unwrap()
    );
    let ended = store
        .release_stale(&swept[0], BrowserNetworkEventReason::Stale)
        .await
        .unwrap();

    assert!(!ended);
    assert_eq!(store.lease_of(&agent(ANN)).await.unwrap().unwrap().id, US_1);
    assert!(
        store
            .stale_leases(start + Duration::minutes(18))
            .await
            .unwrap()
            .is_empty()
    );

    let swept = store
        .stale_leases(start + Duration::minutes(40))
        .await
        .unwrap();
    assert!(
        store
            .release_stale(&swept[0], BrowserNetworkEventReason::Stale)
            .await
            .unwrap()
    );
    assert_eq!(store.lease_of(&agent(ANN)).await.unwrap(), None);
    assert!(
        !store
            .renew(&agent(ANN), US_1, start + Duration::minutes(41))
            .await
            .unwrap()
    );
    assert_eq!(
        newest_events(&pool, ANN).await[0],
        ("released".to_owned(), Some("stale".to_owned()), None)
    );
    // A stale lease doesn't put the agent in line; its computer asks again.
    assert_eq!(waiting_since(&pool, ANN).await, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_third_failed_check_makes_a_proxy_bad_and_moves_its_agent(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    store
        .insert(&proxy(US_1, 8001, ProxyCountry::Us))
        .await
        .unwrap();
    // Postgres keeps microseconds.
    let start = Utc::now().trunc_subsecs(6);
    store.wait(&agent(ANN), start).await.unwrap();
    store.assign_waiting(start, 10).await.unwrap();

    let checks = [
        store.record_check(US_1, false, false, start).await.unwrap(),
        store.record_check(US_1, true, false, start).await.unwrap(),
        store.record_check(US_1, false, false, start).await.unwrap(),
        store.record_check(US_1, false, false, start).await.unwrap(),
    ];
    assert_eq!(
        checks,
        [
            CheckRecorded::Counted,
            CheckRecorded::Counted,
            CheckRecorded::Counted,
            CheckRecorded::Counted,
        ]
    );
    let check_time = start + Duration::minutes(1);
    let bad = store
        .record_check(US_1, false, false, check_time)
        .await
        .unwrap();

    assert_eq!(
        bad,
        CheckRecorded::MarkedBad {
            released: Some(agent(ANN))
        }
    );
    assert_eq!(store.lease_of(&agent(ANN)).await.unwrap(), None);
    assert_eq!(waiting_since(&pool, ANN).await, Some(check_time));
    assert!(
        store
            .due_for_check(start + Duration::hours(1), 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        store.counts().await.unwrap(),
        PoolCounts {
            usable: 0,
            leased: 0,
            bad: 1,
            lapsed: 0,
            waiting: 1,
        }
    );

    store
        .insert(&proxy(US_2, 8002, ProxyCountry::Us))
        .await
        .unwrap();
    let assigned = store.assign_waiting(Utc::now(), 10).await.unwrap();

    assert_eq!(assigned, vec![(agent(ANN), US_2)]);
    assert_eq!(
        newest_events(&pool, ANN).await,
        vec![
            (
                "moved".to_owned(),
                Some("bad".to_owned()),
                Some("US".to_owned())
            ),
            ("released".to_owned(), Some("bad".to_owned()), None),
            ("leased".to_owned(), None, Some("US".to_owned())),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_conclusive_failed_check_makes_a_proxy_bad_at_once(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    store
        .insert(&proxy(US_1, 8001, ProxyCountry::Us))
        .await
        .unwrap();

    let bad = store
        .record_check(US_1, false, true, Utc::now())
        .await
        .unwrap();

    assert_eq!(bad, CheckRecorded::MarkedBad { released: None });
    assert_eq!(store.counts().await.unwrap().bad, 1);
    assert!(!store.has_free(ProxyCountry::Us).await.unwrap());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_proxy_past_its_expiry_lapses_and_its_agent_waits(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    // Postgres keeps microseconds.
    let start = Utc::now().trunc_subsecs(6);
    store
        .insert(&StoredProxy {
            expires_at: Some(start + Duration::hours(1)),
            ..proxy(US_1, 8001, ProxyCountry::Us)
        })
        .await
        .unwrap();
    store
        .insert(&proxy(US_2, 8002, ProxyCountry::Us))
        .await
        .unwrap();
    store.wait(&agent(ANN), start).await.unwrap();
    assert_eq!(
        store.assign_waiting(start, 10).await.unwrap(),
        vec![(agent(ANN), US_1)]
    );

    assert_eq!(
        store.lapse(start + Duration::minutes(59)).await.unwrap(),
        (0, vec![])
    );
    let lapsed = store.lapse(start + Duration::hours(2)).await.unwrap();

    assert_eq!(lapsed, (1, vec![agent(ANN)]));
    assert_eq!(
        waiting_since(&pool, ANN).await,
        Some(start + Duration::hours(2))
    );
    assert_eq!(
        newest_events(&pool, ANN).await[0],
        ("released".to_owned(), Some("lapsed".to_owned()), None)
    );
    assert_eq!(
        store.counts().await.unwrap(),
        PoolCounts {
            usable: 1,
            leased: 0,
            bad: 0,
            lapsed: 1,
            waiting: 1,
        }
    );
    assert_eq!(
        store
            .assign_waiting(start + Duration::hours(2), 10)
            .await
            .unwrap(),
        vec![(agent(ANN), US_2)]
    );
    assert_eq!(
        newest_events(&pool, ANN).await[0],
        (
            "moved".to_owned(),
            Some("lapsed".to_owned()),
            Some("US".to_owned())
        )
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn replacing_a_proxy_keeps_its_lease_and_revives_a_bad_one(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    store
        .insert(&proxy(US_1, 8001, ProxyCountry::Us))
        .await
        .unwrap();
    store
        .insert(&proxy(US_2, 8002, ProxyCountry::Us))
        .await
        .unwrap();
    // Postgres keeps microseconds.
    let start = Utc::now().trunc_subsecs(6);
    store.wait(&agent(ANN), start).await.unwrap();
    store.assign_waiting(start, 1).await.unwrap();
    store.record_check(US_2, false, true, start).await.unwrap();
    let rotated = StoredProxy {
        scheme: ProxyScheme::Socks5,
        credentials: EncryptedProxyCredentials {
            ciphertext: vec![9, 9],
            kms_key_id: "arn:aws:kms:us-east-1:1:key/proxy".to_owned(),
            encryption_version: 1,
        },
        ..proxy(US_1, 8001, ProxyCountry::Us)
    };

    store.replace(&rotated).await.unwrap();
    store
        .replace(&proxy(US_2, 8002, ProxyCountry::Gb))
        .await
        .unwrap();

    assert_eq!(store.lease_of(&agent(ANN)).await.unwrap(), Some(rotated));
    assert_eq!(
        store.find("203.0.113.7", 8002).await.unwrap(),
        Some(proxy(US_2, 8002, ProxyCountry::Gb))
    );
    assert!(store.has_free(ProxyCountry::Gb).await.unwrap());
    assert_eq!(
        store.counts().await.unwrap(),
        PoolCounts {
            usable: 2,
            leased: 1,
            bad: 0,
            lapsed: 0,
            waiting: 0,
        }
    );
    // Importing the same host:port again adds nothing.
    store
        .insert(&proxy(US_3, 8002, ProxyCountry::Us))
        .await
        .unwrap();
    assert_eq!(
        store.find("203.0.113.7", 8002).await.unwrap().unwrap().id,
        US_2
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn removing_a_teammate_ends_its_lease(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    store
        .insert(&proxy(US_1, 8001, ProxyCountry::Us))
        .await
        .unwrap();
    store.wait(&agent(ANN), Utc::now()).await.unwrap();
    store.assign_waiting(Utc::now(), 10).await.unwrap();

    sqlx::query!("DELETE FROM team_agents WHERE user_id = $1", ANN)
        .execute(&pool)
        .await
        .unwrap();

    assert!(store.has_free(ProxyCountry::Us).await.unwrap());
    assert_eq!(store.counts().await.unwrap().leased, 0);
    assert!(newest_events(&pool, ANN).await.is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn events_page_newest_first_from_a_cursor(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    store
        .insert(&proxy(US_1, 8001, ProxyCountry::Us))
        .await
        .unwrap();
    store
        .insert(&proxy(GB_1, 8011, ProxyCountry::Gb))
        .await
        .unwrap();
    store.wait(&agent(ANN), Utc::now()).await.unwrap();
    store.assign_waiting(Utc::now(), 10).await.unwrap();
    assert_eq!(
        store
            .release(&agent(ANN), BrowserNetworkEventReason::Country)
            .await
            .unwrap(),
        Some(US_1)
    );
    assert_eq!(
        store
            .release(&agent(ANN), BrowserNetworkEventReason::Country)
            .await
            .unwrap(),
        None
    );
    sqlx::query!(
        "UPDATE team_agents SET browser_proxy_country = 'GB' WHERE user_id = $1",
        ANN,
    )
    .execute(&pool)
    .await
    .unwrap();
    store.wait(&agent(ANN), Utc::now()).await.unwrap();
    store.assign_waiting(Utc::now(), 10).await.unwrap();

    let first = store.events(&agent(ANN), None, 2).await.unwrap();
    let cursor = EventCursor {
        at: first[1].at,
        id: first[1].id,
    };
    let second = store.events(&agent(ANN), Some(cursor), 2).await.unwrap();

    assert_eq!(
        first
            .iter()
            .map(|event| (event.kind, event.reason, event.country))
            .collect::<Vec<_>>(),
        vec![
            (
                BrowserNetworkEventKind::Moved,
                Some(BrowserNetworkEventReason::Country),
                Some(ProxyCountry::Gb)
            ),
            (
                BrowserNetworkEventKind::Released,
                Some(BrowserNetworkEventReason::Country),
                None
            ),
        ]
    );
    assert_eq!(
        second
            .iter()
            .map(|event| (event.kind, event.reason, event.country))
            .collect::<Vec<_>>(),
        vec![(
            BrowserNetworkEventKind::Leased,
            None,
            Some(ProxyCountry::Us)
        )]
    );
    assert!(store.events(&agent(BEN), None, 2).await.unwrap().is_empty());
}

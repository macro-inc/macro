use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_kms::KmsCiphertext;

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

fn pairs(assigned: Vec<Assignment>) -> Vec<(MacroUserIdStr<'static>, Uuid)> {
    assigned
        .into_iter()
        .map(|assignment| (assignment.agent, assignment.proxy.id))
        .collect()
}

/// A computer asking for its network, as the service does: the lockless
/// renewal, else the locked path for an awake computer.
async fn ask(
    store: &PgBrowserProxyStore,
    agent: &MacroUserIdStr<'_>,
) -> Result<Option<ProxyAtGeneration>, PgBrowserProxiesError> {
    if let Some(kept) = store.renew_kept(agent).await? {
        return Ok(Some(kept.lease));
    }
    Ok(store
        .settle(agent, ComputerPause::NotPaused)
        .await?
        .map(|held| held.lease))
}

fn agent(raw: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(raw).unwrap()
}

fn proxy(id: Uuid, port: u16, country: ProxyCountry) -> StoredProxy {
    StoredProxy {
        id,
        scheme: ProxyScheme::Http,
        host: "203.0.113.7".parse().unwrap(),
        port: std::num::NonZeroU16::new(port).unwrap(),
        country,
        credentials: SealedDirect {
            // Many proxies of one provider share a sign-in; the ciphertexts
            // differ only by the proxy they are bound to.
            ciphertext: KmsCiphertext::for_tests(vec![1, 2, 3]),
            kms_key_id: KmsKeyArn::new("arn:aws:kms:us-east-1:1:key/proxy".to_owned()).unwrap(),
            version: SchemeVersion::new(1),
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

async fn generation(pool: &PgPool, proxy: Uuid) -> i64 {
    sqlx::query_scalar!(
        "SELECT generation FROM agent_browser_proxies WHERE id = $1",
        proxy,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn holder(pool: &PgPool, proxy: Uuid) -> Option<String> {
    sqlx::query_scalar!(
        "SELECT lease_agent_id FROM agent_browser_proxies WHERE id = $1",
        proxy,
    )
    .fetch_one(pool)
    .await
    .unwrap()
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
    // Ben gets in line before Ann; asking again keeps his place.
    assert_eq!(ask(&store, &agent(BEN)).await.unwrap(), None);
    assert_eq!(ask(&store, &agent(ANN)).await.unwrap(), None);
    let bens_place = waiting_since(&pool, BEN).await;
    assert_eq!(ask(&store, &agent(BEN)).await.unwrap(), None);
    assert_eq!(waiting_since(&pool, BEN).await, bens_place);
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );

    let assigned = store.assign_waiting().await.unwrap();
    store.assign_waiting().await.unwrap();

    assert_eq!(pairs(assigned), vec![(agent(BEN), US_1)]);
    assert_eq!(
        store.lease_of(&agent(BEN)).await.unwrap().unwrap(),
        ProxyAtGeneration {
            proxy: proxy(US_1, 8001, ProxyCountry::US),
            generation: 1,
        }
    );
    assert_eq!(waiting_since(&pool, BEN).await, None);
    assert!(waiting_since(&pool, ANN).await.is_some());
    assert_eq!(
        newest_events(&pool, BEN).await,
        vec![
            ("leased".to_owned(), None, Some("US".to_owned())),
            ("direct".to_owned(), Some("none_free".to_owned()), None),
        ]
    );
    assert_eq!(
        newest_events(&pool, ANN).await,
        vec![("direct".to_owned(), Some("none_free".to_owned()), None)]
    );
    assert_eq!(
        store.counts().await.unwrap(),
        PoolCounts {
            usable: 1,
            leased: 1,
            bad: 0,
            lapsed: 0,
            waiting: 1,
            waiting_asking: 1,
        }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_waiter_leases_in_its_country_then_its_last_proxy_then_any(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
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
    for waiter in [ANN, BEN, CY] {
        assert_eq!(ask(&store, &agent(waiter)).await.unwrap(), None);
    }
    for (id, port, country) in [
        (US_1, 8001, ProxyCountry::US),
        (US_2, 8002, ProxyCountry::US),
        (GB_1, 8011, ProxyCountry::GB),
    ] {
        assert!(store.add(&proxy(id, port, country)).await.unwrap());
    }

    let assigned = store.assign_waiting().await.unwrap();

    assert_eq!(
        pairs(assigned),
        vec![(agent(ANN), GB_1), (agent(BEN), US_2), (agent(CY), US_1)]
    );
    assert_eq!(
        newest_events(&pool, CY).await[0],
        ("leased".to_owned(), None, Some("US".to_owned()))
    );
}

/// Finding: a renewal that saw no lease could put an agent back in line
/// after another request leased it a proxy, and the next assignment's
/// unique violation rolled back everyone else's.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_settles_for_one_agent_never_double_its_lease_or_undo_anothers(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    assert!(
        store
            .add(&proxy(US_2, 8002, ProxyCountry::US))
            .await
            .unwrap()
    );
    let other = PgBrowserProxyStore::new(pool.clone());
    let third = PgBrowserProxyStore::new(pool.clone());
    let ann = agent(ANN);
    let ben = agent(BEN);

    let (first, second, bens) =
        tokio::join!(ask(&store, &ann), ask(&other, &ann), ask(&third, &ben),);
    let first = first.unwrap().unwrap();
    let second = second.unwrap().unwrap();
    let bens = bens.unwrap().unwrap();

    assert_eq!(first, second);
    assert_ne!(first.proxy.id, bens.proxy.id);
    assert_eq!(
        store.lease_of(&agent(ANN)).await.unwrap(),
        Some(first.clone())
    );
    assert_eq!(waiting_since(&pool, ANN).await, None);
    assert_eq!(
        newest_events(&pool, ANN).await,
        vec![("leased".to_owned(), None, Some("US".to_owned()))]
    );
    assert_eq!(store.counts().await.unwrap().leased, 2);

    // A lease on a proxy past its expiry ends before the agent is settled,
    // so it gets in line and leases the free one without a conflict.
    sqlx::query!(
        "UPDATE agent_browser_proxies SET expires_at = now() WHERE id = $1",
        first.proxy.id,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE agent_browser_proxies SET lease_agent_id = NULL WHERE id = $1",
        bens.proxy.id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let (first, second) = tokio::join!(ask(&store, &ann), ask(&other, &ann));

    assert_eq!(first.unwrap().unwrap().proxy.id, bens.proxy.id);
    assert_eq!(second.unwrap().unwrap().proxy.id, bens.proxy.id);
    assert_eq!(
        newest_events(&pool, ANN).await[..2],
        [
            (
                "moved".to_owned(),
                Some("lapsed".to_owned()),
                Some("US".to_owned())
            ),
            ("released".to_owned(), Some("lapsed".to_owned()), None),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_assigners_serve_the_line_strictly_oldest_first(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    for waiter in [ANN, BEN, CY, DAN] {
        assert_eq!(ask(&store, &agent(waiter)).await.unwrap(), None);
    }
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    assert!(
        store
            .add(&proxy(US_2, 8002, ProxyCountry::US))
            .await
            .unwrap()
    );
    let other = PgBrowserProxyStore::new(pool.clone());

    let (first, second) = tokio::join!(store.assign_waiting(), other.assign_waiting());
    let mut assigned: Vec<String> = first
        .unwrap()
        .into_iter()
        .chain(second.unwrap())
        .map(|assignment| assignment.agent.as_ref().to_owned())
        .collect();
    assigned.sort();

    assert_eq!(assigned, vec![ANN.to_owned(), BEN.to_owned()]);
    assert!(waiting_since(&pool, CY).await.is_some());
    assert!(waiting_since(&pool, DAN).await.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_waiter_whose_computer_stopped_asking_keeps_its_place_but_isnt_served(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert_eq!(ask(&store, &agent(ANN)).await.unwrap(), None);
    assert_eq!(ask(&store, &agent(BEN)).await.unwrap(), None);
    sqlx::query!(
        r#"
        UPDATE team_agents
        SET browser_network_asked_at = now() - interval '20 minutes'
        WHERE user_id = $1
        "#,
        ANN,
    )
    .execute(&pool)
    .await
    .unwrap();
    let anns_place = waiting_since(&pool, ANN).await;
    assert_eq!(store.counts().await.unwrap().waiting_asking, 1);
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );

    let assigned = store.assign_waiting().await.unwrap();

    assert_eq!(pairs(assigned), vec![(agent(BEN), US_1)]);
    assert_eq!(waiting_since(&pool, ANN).await, anns_place);

    // Back and asking, she is first in line for the next proxy.
    assert_eq!(ask(&store, &agent(ANN)).await.unwrap(), None);
    assert_eq!(waiting_since(&pool, ANN).await, anns_place);
    assert!(
        store
            .add(&proxy(US_2, 8002, ProxyCountry::US))
            .await
            .unwrap()
    );
    assert_eq!(
        pairs(store.assign_waiting().await.unwrap()),
        vec![(agent(ANN), US_2)]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_new_sign_in_moves_the_generation_so_an_older_one_no_longer_matches(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    let leased = ask(&store, &agent(ANN)).await.unwrap().unwrap();
    let rotated = StoredProxy {
        credentials: SealedDirect {
            ciphertext: KmsCiphertext::for_tests(vec![9, 9]),
            kms_key_id: KmsKeyArn::new("arn:aws:kms:us-east-1:1:key/proxy".to_owned()).unwrap(),
            version: SchemeVersion::new(1),
        },
        ..proxy(US_1, 8001, ProxyCountry::US)
    };

    assert!(store.replace(&rotated, leased.generation).await.unwrap());
    // A second import that read the old generation loses.
    assert!(!store.replace(&rotated, leased.generation).await.unwrap());

    let renewed = ask(&store, &agent(ANN)).await.unwrap().unwrap();
    assert_eq!(
        renewed,
        ProxyAtGeneration {
            proxy: rotated,
            generation: leased.generation + 1,
        }
    );
    assert_eq!(holder(&pool, US_1).await.as_deref(), Some(ANN));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_check_started_before_a_rotation_doesnt_count(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    let claimed = store.claim_due_checks(10).await.unwrap();
    assert_eq!(claimed.len(), 1);
    assert!(
        store
            .replace(&proxy(US_1, 8001, ProxyCountry::GB), 0)
            .await
            .unwrap()
    );

    let recorded = store
        .record_check(
            US_1,
            claimed[0].generation,
            None,
            false,
            CheckWeight::Conclusive,
        )
        .await
        .unwrap();

    assert_eq!(recorded, CheckRecorded::Superseded);
    assert_eq!(store.counts().await.unwrap().bad, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_claims_never_check_one_proxy_twice_an_interval(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    for (id, port) in [(US_1, 8001), (US_2, 8002), (US_3, 8003)] {
        assert!(store.add(&proxy(id, port, ProxyCountry::US)).await.unwrap());
    }
    let other = PgBrowserProxyStore::new(pool.clone());

    let (first, second) = tokio::join!(store.claim_due_checks(10), other.claim_due_checks(10));
    let mut claimed: Vec<Uuid> = first
        .unwrap()
        .into_iter()
        .chain(second.unwrap())
        .map(|claimed| claimed.proxy.id)
        .collect();
    claimed.sort();

    assert_eq!(claimed, vec![US_1, US_2, US_3]);
    assert!(store.claim_due_checks(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_second_failed_check_makes_a_proxy_bad_and_moves_its_agent(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    let leased = ask(&store, &agent(ANN)).await.unwrap().unwrap();

    let mut checks = Vec::new();
    for passed in [false, true, false] {
        checks.push(
            store
                .record_check(US_1, leased.generation, None, passed, CheckWeight::Routine)
                .await
                .unwrap(),
        );
    }
    assert_eq!(checks, vec![CheckRecorded::Counted; 3]);
    assert!(
        store
            .add(&proxy(US_2, 8002, ProxyCountry::US))
            .await
            .unwrap()
    );

    let bad = store
        .record_check(US_1, leased.generation, None, false, CheckWeight::Routine)
        .await
        .unwrap();

    assert_eq!(
        bad,
        CheckRecorded::MarkedBad {
            released: Some(agent(ANN))
        }
    );
    // The line was served in the same step.
    assert_eq!(holder(&pool, US_2).await.as_deref(), Some(ANN));
    assert_eq!(waiting_since(&pool, ANN).await, None);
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
    assert_eq!(
        store.counts().await.unwrap(),
        PoolCounts {
            usable: 1,
            leased: 1,
            bad: 1,
            lapsed: 0,
            waiting: 0,
            waiting_asking: 0,
        }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_identical_reimport_revives_a_bad_proxy_once(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    assert_eq!(
        store
            .record_check(US_1, 0, None, false, CheckWeight::Conclusive)
            .await
            .unwrap(),
        CheckRecorded::MarkedBad { released: None }
    );
    let found = store
        .find(
            &"203.0.113.7".parse().unwrap(),
            std::num::NonZeroU16::new(8001).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.status, ProxyStatus::Bad);

    assert!(store.revive(US_1, found.current.generation).await.unwrap());
    assert!(!store.revive(US_1, found.current.generation).await.unwrap());

    let found = store
        .find(
            &"203.0.113.7".parse().unwrap(),
            std::num::NonZeroU16::new(8001).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.status, ProxyStatus::Healthy);
    // Revived at a new generation, so a report or check from its bad days
    // no longer applies.
    assert_eq!(found.current.generation, 2);
    assert_eq!(store.claim_due_checks(10).await.unwrap().len(), 1);
    // The same host:port again adds nothing.
    assert!(
        !store
            .add(&proxy(US_2, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn events_follow_the_database_clock_with_one_direct_per_wait(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    for _ in 0..3 {
        assert_eq!(ask(&store, &agent(ANN)).await.unwrap(), None);
    }
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    let leased = ask(&store, &agent(ANN)).await.unwrap().unwrap();
    store
        .record_check(
            US_1,
            leased.generation,
            None,
            false,
            CheckWeight::Conclusive,
        )
        .await
        .unwrap();
    assert_eq!(ask(&store, &agent(ANN)).await.unwrap(), None);

    let events = store.events(&agent(ANN), None, 10).await.unwrap();

    assert_eq!(
        events
            .iter()
            .map(|event| (event.kind, event.reason))
            .collect::<Vec<_>>(),
        vec![
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::NoneFree)
            ),
            (
                BrowserNetworkEventKind::Released,
                Some(BrowserNetworkEventReason::Bad)
            ),
            (BrowserNetworkEventKind::Leased, None),
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::NoneFree)
            ),
        ]
    );
    // Each was stamped by the database's clock as it was written, so time
    // never runs backwards down the page.
    assert!(events.windows(2).all(|pair| pair[0].at >= pair[1].at));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_renewal_that_raced_the_stale_sweep_keeps_the_lease(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    let leased = ask(&store, &agent(ANN)).await.unwrap().unwrap();
    let backdate = || {
        sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET lease_renewed_at = now() - interval '20 minutes'
            WHERE id = $1
            "#,
            US_1,
        )
        .execute(&pool)
    };
    backdate().await.unwrap();
    let swept = store.stale_leases().await.unwrap();
    assert_eq!(swept.len(), 1);
    assert_eq!(
        (swept[0].proxy_id, swept[0].generation, swept[0].past_grace),
        (US_1, leased.generation, false)
    );

    // The computer renews between the sweep's read and its release.
    ask(&store, &agent(ANN)).await.unwrap();
    assert!(
        !store
            .release_stale(&swept[0], BrowserNetworkEventReason::Stale)
            .await
            .unwrap()
    );
    assert_eq!(holder(&pool, US_1).await.as_deref(), Some(ANN));
    assert!(store.stale_leases().await.unwrap().is_empty());

    backdate().await.unwrap();
    let swept = store.stale_leases().await.unwrap();
    assert!(
        store
            .release_stale(&swept[0], BrowserNetworkEventReason::Stale)
            .await
            .unwrap()
    );
    assert_eq!(store.lease_of(&agent(ANN)).await.unwrap(), None);
    assert_eq!(
        newest_events(&pool, ANN).await[0],
        ("released".to_owned(), Some("stale".to_owned()), None)
    );
    // A stale lease doesn't put the agent in line; its computer asks again.
    assert_eq!(waiting_since(&pool, ANN).await, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_proxy_past_its_expiry_lapses_and_its_agent_moves(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&StoredProxy {
                expires_at: Some(Utc::now() + chrono::Duration::hours(1)),
                ..proxy(US_1, 8001, ProxyCountry::US)
            })
            .await
            .unwrap()
    );
    assert!(
        store
            .add(&proxy(US_2, 8002, ProxyCountry::US))
            .await
            .unwrap()
    );
    assert_eq!(
        ask(&store, &agent(ANN)).await.unwrap().unwrap().proxy.id,
        US_1
    );
    assert_eq!(store.lapse().await.unwrap(), 0);

    sqlx::query!(
        "UPDATE agent_browser_proxies SET expires_at = now() WHERE id = $1",
        US_1,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(store.lapse().await.unwrap(), 1);

    assert_eq!(holder(&pool, US_2).await.as_deref(), Some(ANN));
    assert_eq!(
        newest_events(&pool, ANN).await[..2],
        [
            (
                "moved".to_owned(),
                Some("lapsed".to_owned()),
                Some("US".to_owned())
            ),
            ("released".to_owned(), Some("lapsed".to_owned()), None),
        ]
    );
    assert_eq!(store.counts().await.unwrap().lapsed, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_moves_to_a_free_proxy_in_its_country_in_one_step(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    ask(&store, &agent(ANN)).await.unwrap();
    sqlx::query!(
        "UPDATE team_agents SET browser_proxy_country = 'GB' WHERE user_id = ANY($1)",
        &[ANN.to_owned(), BEN.to_owned()],
    )
    .execute(&pool)
    .await
    .unwrap();
    // Ben waits for Britain too, ahead of Ann's move.
    assert_eq!(ask(&store, &agent(BEN)).await.unwrap(), None);
    assert!(
        store
            .add(&proxy(GB_1, 8011, ProxyCountry::GB))
            .await
            .unwrap()
    );

    // The line is served first: Ben takes the British proxy, Ann stays.
    assert_eq!(
        ask(&store, &agent(ANN)).await.unwrap().unwrap().proxy.id,
        US_1
    );
    assert_eq!(holder(&pool, GB_1).await.as_deref(), Some(BEN));

    sqlx::query!(
        "UPDATE agent_browser_proxies SET lease_agent_id = NULL WHERE id = $1",
        GB_1,
    )
    .execute(&pool)
    .await
    .unwrap();
    let moved = ask(&store, &agent(ANN)).await.unwrap().unwrap();

    assert_eq!(moved.proxy.id, GB_1);
    assert_eq!(holder(&pool, US_1).await, None);
    assert_eq!(generation(&pool, GB_1).await, moved.generation);
    assert_eq!(
        newest_events(&pool, ANN).await[..2],
        [
            (
                "moved".to_owned(),
                Some("country".to_owned()),
                Some("GB".to_owned())
            ),
            ("released".to_owned(), Some("country".to_owned()), None),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn removing_a_teammate_ends_its_lease(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    ask(&store, &agent(ANN)).await.unwrap();

    sqlx::query!("DELETE FROM team_agents WHERE user_id = $1", ANN)
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(holder(&pool, US_1).await, None);
    assert_eq!(store.counts().await.unwrap().leased, 0);
    assert!(newest_events(&pool, ANN).await.is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn events_page_newest_first_from_a_cursor(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert_eq!(ask(&store, &agent(ANN)).await.unwrap(), None);
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    ask(&store, &agent(ANN)).await.unwrap();

    let first = store.events(&agent(ANN), None, 1).await.unwrap();
    let cursor = EventCursor {
        at: first[0].at,
        id: first[0].id,
    };
    let second = store.events(&agent(ANN), Some(cursor), 2).await.unwrap();

    assert_eq!(first[0].kind, BrowserNetworkEventKind::Leased);
    assert_eq!(first[0].country, Some(ProxyCountry::US));
    assert_eq!(
        second.iter().map(|event| event.kind).collect::<Vec<_>>(),
        vec![BrowserNetworkEventKind::Direct]
    );
    assert!(store.events(&agent(BEN), None, 2).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_renewal_past_the_grace_window_never_resurrects_the_lease(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    let leased = ask(&store, &agent(ANN)).await.unwrap().unwrap();
    sqlx::query!(
        "UPDATE agent_browser_proxies SET lease_renewed_at = now() - interval '61 minutes' WHERE id = $1",
        US_1,
    )
    .execute(&pool)
    .await
    .unwrap();

    // The lockless renewal declines it; the locked one ends it and serves
    // the line, which gives the same proxy back as a new lease.
    let renewed = ask(&store, &agent(ANN)).await.unwrap().unwrap();
    assert_eq!(renewed.proxy.id, US_1);
    assert!(renewed.generation > leased.generation);
    let events = newest_events(&pool, ANN).await;
    assert_eq!(events[0].0, "leased");
    assert_eq!(
        (events[1].0.as_str(), events[1].1.as_deref()),
        ("released", Some("paused_grace"))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_import_that_loses_a_race_writes_nothing(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    let applied = store
        .apply_import(&[
            ImportWrite::Add(proxy(US_2, 8002, ProxyCountry::US)),
            // Someone else's generation: this write loses.
            ImportWrite::Replace {
                proxy: proxy(US_1, 8001, ProxyCountry::GB),
                generation: 7,
            },
        ])
        .await
        .unwrap();
    assert_eq!(applied, None);
    let count = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM agent_browser_proxies"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_browser_network_key_finds_its_agent_until_it_is_replaced_or_cleared(pool: PgPool) {
    use crate::pg_team_agents_repo::PgTeamAgentsRepo;
    use team_agents_core::browser_network::key::BrowserNetworkKey;
    use team_agents_core::ports::TeamAgentRepository as _;

    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    let repo = PgTeamAgentsRepo::new(pool.clone());
    let first = BrowserNetworkKey::mint();
    repo.set_browser_network_key(&agent(ANN), Some(first.hash()))
        .await
        .unwrap();
    assert_eq!(
        store.computer_for_key(first.hash()).await.unwrap(),
        Some(team_agents_core::browser_proxies::ComputerCaller {
            agent: agent(ANN),
            team: TEAM,
        })
    );

    // A new enrollment's key replaces it; a release clears it.
    let second = BrowserNetworkKey::mint();
    repo.set_browser_network_key(&agent(ANN), Some(second.hash()))
        .await
        .unwrap();
    assert_eq!(store.computer_for_key(first.hash()).await.unwrap(), None);
    assert!(
        store
            .computer_for_key(second.hash())
            .await
            .unwrap()
            .is_some()
    );
    repo.set_browser_network_key(&agent(ANN), None)
        .await
        .unwrap();
    assert_eq!(store.computer_for_key(second.hash()).await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_observation_counts_only_for_the_lease_still_held_and_a_fallback_once(pool: PgPool) {
    insert_team_and_agents(&pool).await;
    let store = PgBrowserProxyStore::new(pool.clone());
    assert!(
        store
            .add(&proxy(US_1, 8001, ProxyCountry::US))
            .await
            .unwrap()
    );
    let held = ask(&store, &agent(ANN)).await.unwrap().unwrap();
    let fallback = |id: u128| Observation::Fallback {
        reason: team_agents_core::browser_network::FallbackReason::ProbeFailed,
        id: Uuid::from_u128(id),
    };

    // A fallback from an older generation of it: the past, nothing written.
    assert_eq!(
        store
            .record_observation(&agent(ANN), Some((US_1, held.generation - 1)), fallback(1))
            .await
            .unwrap(),
        None
    );
    // From the lease it holds: written once, however often it is told.
    assert!(
        store
            .record_observation(&agent(ANN), Some((US_1, held.generation)), fallback(2))
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        store
            .record_observation(&agent(ANN), Some((US_1, held.generation)), fallback(2))
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        newest_events(&pool, ANN).await,
        vec![
            ("direct".to_owned(), Some("probe_failed".to_owned()), None),
            ("leased".to_owned(), None, Some("US".to_owned())),
        ]
    );
}

//! The teammates' monthly spending cap on the CAPTCHA routes: at a reached
//! limit nothing starts and nothing reaches CapSolver.

use super::*;

/// A gateway over `pool` and `emulator` whose teammate is at its limit.
fn at_the_limit(pool: &PgPool, emulator: &CapsolverEmulator) -> Router {
    router(CaptchaGateway::new(
        access(true),
        Arc::new(FixedCap::reached()),
        Capsolver::new("capsolver-key", &emulator.base_url()).unwrap(),
        Arc::new(RecordingUsage::default()),
        ledgers(pool, FAST),
    ))
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn at_the_spending_limit_no_run_starts(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let app = at_the_limit(&pool, &emulator);

    let (status, body) = answer(&app, runs_request("mak_agent")).await;

    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(body["code"], "budget_reached");
    let runs = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM agent_captcha_runs"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(runs, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn at_the_spending_limit_a_solve_never_reaches_capsolver(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    // The run started before the limit was reached.
    let (open, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&open, "mak_agent").await;
    let app = at_the_limit(&pool, &emulator);
    let body = json!({
        "solveId": SOLVE,
        "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
    });

    let (status, answered) = answer(&app, solve_request("mak_agent", &run, body)).await;

    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{answered}");
    assert_eq!(answered["code"], "budget_reached");
    assert!(emulator.created_tasks().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn at_the_spending_limit_a_recognition_never_reaches_capsolver(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (open, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&open, "mak_agent").await;
    let app = at_the_limit(&pool, &emulator);

    let (status, answered) = answer(&app, recognize_request("mak_agent", &run, tiles(1))).await;

    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{answered}");
    assert_eq!(answered["code"], "budget_reached");
    assert!(emulator.created_tasks().is_empty());
}

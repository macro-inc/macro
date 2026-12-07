use crate::model::{Event, SessionOutcome, Status};
use crate::ports::inbound::{Connect, Housekeeping, Proxy};
use crate::service::testing::{
    Harness, RefreshPlan, Setup, T0, TTL, WEB_CALLBACK, capture, captured, get, provider, user,
};

/// Makes the refresher answer `plan` for one account's tokens.
fn plan_for(h: &Harness, account: &str, plan: RefreshPlan) {
    h.refresher
        .by_account
        .lock()
        .unwrap()
        .insert(account.into(), plan);
}

#[tokio::test]
async fn refresh_due_refreshes_only_what_expires_within_the_horizon() {
    let h = Harness::new();
    let ada = user("ada");
    let soon = h.stored(&ada, "c1", "alice-1", Some(T0 + 100)).await;
    let later = h.stored(&ada, "c2", "bob-1", Some(T0 + 1_000)).await;
    let never = h.stored(&ada, "c3", "cy-1", None).await;
    assert_eq!(h.service.refresh_due(500, 10).await, Ok(1));
    assert_eq!(h.token_of(&soon).await, "alice-2");
    assert_eq!(h.repo.row(&soon).expires_at, Some(T0 + TTL));
    assert_eq!(h.repo.row(&later).version, 1);
    assert_eq!(h.repo.row(&never).version, 1);
    assert!(h.http.seen().is_empty(), "a sweep calls no API");
}

#[tokio::test]
async fn refresh_due_takes_at_most_limit_oldest_first() {
    let h = Harness::new();
    let ada = user("ada");
    let a = h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    let b = h.stored(&ada, "c2", "bob-1", Some(T0 + 20)).await;
    let c = h.stored(&ada, "c3", "cy-1", Some(T0 + 30)).await;
    assert_eq!(h.service.refresh_due(600, 2).await, Ok(2));
    let bumped: Vec<bool> = [&a, &b, &c]
        .iter()
        .map(|id| h.repo.row(id).version > 1)
        .collect();
    assert_eq!(bumped, [true, true, false]);
    assert_eq!(h.service.refresh_due(600, 2).await, Ok(1));
    assert_eq!(h.service.refresh_due(600, 2).await, Ok(0));
    assert_eq!(h.refreshes(), 3);
}

#[tokio::test]
async fn refresh_due_skips_reauth_and_unrefreshable_connections() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    h.repo
        .rows
        .lock()
        .unwrap()
        .get_mut(&id)
        .unwrap()
        .connection
        .status = Status::NeedsReauth;
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(0));
    let h = Harness::with(Setup {
        refresher: false,
        ..Setup::default()
    });
    let id = h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(0));
    assert!(h.events().is_empty());
    assert_eq!(h.repo.row(&id).connection.status, Status::Active);
}

#[tokio::test]
async fn refresh_due_turns_a_revoked_grant_into_needs_reauth_and_counts_nothing() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    *h.refresher.plan.lock().unwrap() = RefreshPlan::Revoked;
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(0));
    assert_eq!(h.repo.row(&id).connection.status, Status::NeedsReauth);
    assert_eq!(
        h.events(),
        vec![Event::StatusChanged {
            user: ada.clone(),
            connection: id.clone(),
            status: Status::NeedsReauth,
        }]
    );
    assert_eq!(
        h.service.refresh_due(600, 10).await,
        Ok(0),
        "not tried again"
    );
    assert_eq!(h.refreshes(), 1);
}

#[tokio::test]
async fn refresh_due_racing_calls_refreshes_once() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    let sweep = h.service.refresh_due(600, 10);
    let calls = futures::future::join_all((0..4).map(|_| h.service.call(&ada, &id, get("/v1/x"))));
    let (swept, calls) = futures::join!(sweep, calls);
    assert!(matches!(swept, Ok(0 | 1)), "{swept:?}");
    for res in calls {
        assert_eq!(res.unwrap().status(), 200);
    }
    assert_eq!(h.refreshes(), 1);
}

#[tokio::test]
async fn expire_sessions_finishes_only_overdue_pending_sessions() {
    let h = Harness::new();
    let ada = user("ada");
    let opts = || crate::model::ConnectOptions {
        scopes: vec![],
        callback_url: url::Url::parse(WEB_CALLBACK).unwrap(),
    };
    let target = || crate::model::ConnectTarget::Provider(provider());
    let early = h.service.begin(&ada, target(), opts()).await.unwrap();
    h.set_now(T0 + 300);
    let late = h.service.begin(&ada, target(), opts()).await.unwrap();
    h.set_now(early.expires_at);
    assert_eq!(
        h.service.expire_sessions().await,
        Ok(0),
        "not past its expiry yet"
    );
    h.set_now(early.expires_at + 1);
    assert_eq!(h.service.expire_sessions().await, Ok(1));
    assert!(matches!(
        h.service.session(&ada, &early.id).await,
        Ok(SessionOutcome::Expired)
    ));
    assert!(matches!(
        h.service.session(&ada, &late.id).await,
        Ok(SessionOutcome::Pending)
    ));
    assert_eq!(h.service.expire_sessions().await, Ok(0));
}

#[tokio::test]
async fn expire_sessions_takes_every_batch() {
    let h = Harness::new();
    let ada = user("ada");
    let opts = || crate::model::ConnectOptions {
        scopes: vec![],
        callback_url: url::Url::parse(WEB_CALLBACK).unwrap(),
    };
    let mut last = T0;
    for _ in 0..200 {
        let s = h
            .service
            .begin(
                &ada,
                crate::model::ConnectTarget::Provider(provider()),
                opts(),
            )
            .await
            .unwrap();
        last = s.expires_at;
    }
    h.set_now(last + 1);
    assert_eq!(h.service.expire_sessions().await, Ok(200));
    assert_eq!(h.service.expire_sessions().await, Ok(0));
}

#[tokio::test]
async fn refresh_due_rechecks_the_row_it_reads() {
    // Expiring at exactly the horizon: not due (the horizon is exclusive).
    let h = Harness::new();
    let ada = user("ada");
    h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    *h.repo.on_get.lock().unwrap() = Some((1, Box::new(|row| row.expires_at = Some(T0 + 600))));
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(0));
    assert_eq!(h.refreshes(), 0);
    // Refreshed by someone else meanwhile: no longer due.
    let h = Harness::new();
    h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    *h.repo.on_get.lock().unwrap() = Some((1, Box::new(|row| row.expires_at = Some(T0 + TTL))));
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(0));
    assert_eq!(h.refreshes(), 0);
}

#[tokio::test]
async fn rows_it_cannot_refresh_back_off_and_never_starve_the_rest() {
    let h = Harness::new();
    let ada = user("ada");
    plan_for(&h, "down", RefreshPlan::Unavailable);
    let stuck: Vec<_> = futures::future::join_all((0..3).map(|i| {
        let ada = ada.clone();
        let h = &h;
        async move {
            h.stored(
                &ada,
                &format!("d{i}"),
                &format!("down{i}-1"),
                Some(T0 + 10 + i),
            )
            .await
        }
    }))
    .await;
    // `down0`… are different accounts; all of them fail.
    for i in 0..3 {
        plan_for(&h, &format!("down{i}"), RefreshPlan::Unavailable);
    }
    let healthy = h.stored(&ada, "ok", "alice-1", Some(T0 + 100)).await;
    // Round one: the two oldest fail and back off.
    assert_eq!(h.service.refresh_due(600, 2).await, Ok(0));
    // Round two skips them: the third fails, then the healthy row refreshes.
    assert_eq!(h.service.refresh_due(600, 2).await, Ok(1));
    assert_eq!(h.token_of(&healthy).await, "alice-2");
    assert_eq!(h.refreshes(), 4);
    for id in &stuck {
        let row = h.repo.row(id);
        assert_eq!((row.connection.status, row.version), (Status::Active, 1));
    }
    assert!(h.events().is_empty(), "an outage marks nothing");
    // Still in backoff: nothing is tried.
    assert_eq!(h.service.refresh_due(600, 2).await, Ok(0));
    assert_eq!(h.refreshes(), 4);
}

#[tokio::test]
async fn a_backed_off_row_is_tried_again_later_with_a_doubling_wait() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    *h.refresher.plan.lock().unwrap() = RefreshPlan::Unavailable;
    let tries_at = |t: u64| {
        let h = &h;
        async move {
            h.set_now(t);
            let before = h.refreshes();
            h.service.refresh_due(600, 10).await.unwrap();
            h.refreshes() - before
        }
    };
    assert_eq!(tries_at(T0).await, 1);
    assert_eq!(tries_at(T0 + 59).await, 0);
    assert_eq!(
        tries_at(T0 + 60).await,
        1,
        "a minute after the first failure"
    );
    assert_eq!(tries_at(T0 + 60 + 119).await, 0);
    assert_eq!(tries_at(T0 + 60 + 120).await, 1, "then two minutes");
    // Once it succeeds, its backoff is gone.
    *h.refresher.plan.lock().unwrap() = RefreshPlan::Rotate;
    assert_eq!(tries_at(T0 + 180 + 240).await, 1);
    assert_eq!(h.token_of(&id).await, "alice-2");
    assert_eq!(h.repo.row(&id).connection.status, Status::Active);
}

#[test]
fn the_backoff_doubles_up_to_its_cap() {
    let waits: Vec<u64> = (1..=8).map(super::backoff_secs).collect();
    assert_eq!(waits, [60, 120, 240, 480, 960, 1_800, 1_800, 1_800]);
    assert_eq!(super::backoff_secs(u32::MAX), 1_800);
}

#[tokio::test]
async fn rows_with_no_refresher_back_off_too() {
    let h = Harness::with(Setup {
        refresher: false,
        ..Setup::default()
    });
    let ada = user("ada");
    h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    h.stored(&ada, "c2", "bob-1", Some(T0 + 20)).await;
    assert_eq!(h.service.refresh_due(600, 1).await, Ok(0));
    let gets = h.repo.gets.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(h.service.refresh_due(600, 1).await, Ok(0));
    assert_eq!(
        h.repo.gets.load(std::sync::atomic::Ordering::SeqCst),
        gets + 1,
        "the second round reads the next row, not the first again"
    );
}

#[tokio::test(start_paused = true)]
async fn a_stalled_provider_does_not_hold_a_healthy_row_past_one_round() {
    let h = Harness::new();
    let ada = user("ada");
    for i in 0..10 {
        let account = format!("slow{i}");
        plan_for(&h, &account, RefreshPlan::Stall(30));
        h.stored(
            &ada,
            &format!("s{i}"),
            &format!("{account}-1"),
            Some(T0 + i),
        )
        .await;
    }
    let healthy = h.stored(&ada, "ok", "alice-1", Some(T0 + 100)).await;
    let started = tokio::time::Instant::now();
    assert_eq!(h.service.refresh_due(600, 100).await, Ok(1));
    assert_eq!(h.token_of(&healthy).await, "alice-2");
    let took = started.elapsed().as_secs();
    assert!(
        took <= 60,
        "ten 30 s stalls ran a few at a time, not in turn: {took} s"
    );
}

#[tokio::test]
async fn a_token_with_no_way_to_refresh_is_used_until_it_expires() {
    // A token with an expiry and no refresh token: the refresher answers
    // `Revoked`. The sweep leaves it alone until it has expired.
    let h = Harness::new();
    let ada = user("ada");
    let id = h
        .stored_without_refresh(&ada, "c1", "alice-1", Some(T0 + 100))
        .await;
    *h.refresher.plan.lock().unwrap() = RefreshPlan::Revoked;
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(0));
    assert_eq!(h.repo.row(&id).connection.status, Status::Active);
    assert!(h.events().is_empty());
    // Calls go on with it meanwhile, even inside the early-refresh window.
    h.set_now(T0 + 50);
    let res = h.service.call(&ada, &id, get("/v1/x")).await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(h.repo.row(&id).connection.status, Status::Active);
    // Once it has expired, the next sweep marks it.
    h.set_now(T0 + 100 + 3_600);
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(0));
    assert_eq!(h.repo.row(&id).connection.status, Status::NeedsReauth);
    assert_eq!(h.events().len(), 1);
}

#[tokio::test]
async fn a_vault_outage_during_the_sweep_marks_nothing_and_backs_off() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    h.vault
        .broken
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(0));
    assert_eq!(h.repo.row(&id).connection.status, Status::Active);
    assert!(h.events().is_empty());
    h.vault
        .broken
        .store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(0), "backed off");
    h.set_now(T0 + 60);
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(1));
}

#[test]
fn a_token_is_due_at_the_lead_or_half_its_lifetime_whichever_is_later() {
    use super::super::refresh::due_at;
    // No issue time: the lead alone.
    assert_eq!(due_at(T0 + 3_600, None, 900), T0 + 2_700);
    // An hour-long token: the lead (15 min) is shorter than half its life.
    assert_eq!(due_at(T0 + 3_600, Some(T0), 900), T0 + 2_700);
    // A six-minute token: half its life, three minutes in.
    assert_eq!(due_at(T0 + 360, Some(T0), 900), T0 + 180);
    // Issued at or after its expiry: due when it expires.
    assert_eq!(due_at(T0 + 10, Some(T0 + 20), 900), T0 + 10);
    assert_eq!(due_at(100, None, 900), 0);
}

#[tokio::test]
async fn refresh_due_records_the_oldest_due_age_on_its_span() {
    let h = Harness::new();
    let ada = user("ada");
    capture();
    h.service.refresh_due(900, 10).await.unwrap();
    let empty = captured();
    assert!(empty.contains("oldest_due_age_seconds=0"), "{empty}");

    // The oldest of two due rows counts; this one stays stuck.
    let id = h.stored(&ada, "c1", "alice-1", Some(T0 + 300)).await;
    h.stored(&ada, "c2", "bob-1", Some(T0 + 500)).await;
    plan_for(&h, "alice", RefreshPlan::Unavailable);
    capture();
    h.service.refresh_due(900, 10).await.unwrap();
    let first = captured();
    assert!(first.contains("oldest_due_age_seconds=600"), "{first}");

    // Waiting out its backoff, it isn't read, yet it still counts.
    h.set_now(T0 + 30);
    let reads = h.repo.gets.load(std::sync::atomic::Ordering::SeqCst);
    capture();
    h.service.refresh_due(900, 10).await.unwrap();
    let waiting = captured();
    assert!(waiting.contains("oldest_due_age_seconds=630"), "{waiting}");
    assert_eq!(h.repo.gets.load(std::sync::atomic::Ordering::SeqCst), reads);

    // Still stuck long after: the age grows with the clock.
    h.set_now(T0 + 3_600);
    capture();
    h.service.refresh_due(900, 10).await.unwrap();
    let later = captured();
    assert!(later.contains("oldest_due_age_seconds=4200"), "{later}");
    assert_eq!(h.repo.row(&id).version, 1);
}

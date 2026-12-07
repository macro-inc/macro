use crate::model::{Event, SessionOutcome, Status};
use crate::ports::inbound::{Connect, Housekeeping, Proxy};
use crate::service::testing::{
    Harness, RefreshPlan, Setup, T0, TTL, WEB_CALLBACK, get, provider, user,
};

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
    h.stored(&ada, "c1", "alice-1", Some(T0 + 10)).await;
    assert_eq!(h.service.refresh_due(600, 10).await, Ok(0));
    assert!(h.events().is_empty());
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

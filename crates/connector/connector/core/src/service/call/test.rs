use std::sync::atomic::Ordering;

use bytes::Bytes;
use futures::FutureExt;
use http_body_util::BodyExt;

use crate::model::{ERROR_HEADER, Error, Event, Status};
use crate::ports::inbound::Proxy;
use crate::ports::outbound::Vault;
use crate::service::call::{HOP_BY_HOP, MAX_PEEK, refuse_dot_segments};
use crate::service::testing::{
    ALLOWED_HOST, BASE, Harness, RefreshPlan, Setup, SlackLike, T0, TTL, get, issuing_client, read,
    streamed, user, whole,
};

#[tokio::test]
async fn a_live_call_goes_under_the_base_url_signed_with_the_stored_token() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    let res = h
        .service
        .call(&ada, &id, get("/v1/search?q=x"))
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(read(res.into_body()).await, "alice-1");
    let seen = h.http.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].uri, format!("{BASE}/v1/search?q=x"));
    assert_eq!(
        seen[0].headers[http::header::AUTHORIZATION],
        "Bearer alice-1"
    );
}

#[tokio::test]
async fn a_401_refreshes_once_retries_and_stores_the_new_token() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    h.http.live.lock().unwrap().clear(); // the vendor stopped taking alice-1
    let res = h.service.call(&ada, &id, get("/v1/x")).await.unwrap();
    assert_eq!(res.status(), 200);
    let auths: Vec<_> = h
        .http
        .seen()
        .iter()
        .map(|s| s.headers[http::header::AUTHORIZATION].clone())
        .collect();
    assert_eq!(auths, ["Bearer alice-1", "Bearer alice-2"]);
    assert_eq!(h.refreshes(), 1);
    assert_eq!(h.token_of(&id).await, "alice-2");
    let row = h.repo.row(&id);
    assert_eq!(row.version, 2);
    assert_eq!(row.expires_at, Some(T0 + TTL));
    assert_eq!(row.connection.status, Status::Active);
}

#[tokio::test]
async fn a_token_about_to_expire_is_refreshed_before_the_call() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0 + 60)).await;
    let res = h.service.call(&ada, &id, get("/v1/x")).await.unwrap();
    assert_eq!(res.status(), 200);
    let seen = h.http.seen();
    assert_eq!(seen.len(), 1, "no wasted 401");
    assert_eq!(
        seen[0].headers[http::header::AUTHORIZATION],
        "Bearer alice-2"
    );
}

#[tokio::test]
async fn a_token_outside_the_early_window_is_not_refreshed() {
    let h = Harness::new();
    let ada = user("ada");
    let early = h.service.config.refresh_early_secs;
    let id = h.stored(&ada, "c1", "alice-1", Some(T0 + early + 1)).await;
    h.service.call(&ada, &id, get("/v1/x")).await.unwrap();
    assert_eq!(h.refreshes(), 0);
}

#[tokio::test]
async fn a_refresh_done_by_someone_else_is_reused_not_repeated() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0)).await;
    // Another request refreshed to alice-2 while this one waited for the lock.
    let fresh = h
        .vault
        .seal(
            &ada,
            &id,
            &crate::service::testing::token("alice-2", Some(T0 + TTL)),
        )
        .await
        .unwrap();
    h.http.make_live("alice-2");
    *h.repo.on_get.lock().unwrap() = Some((
        2,
        Box::new(move |row| {
            row.sealed = fresh.clone();
            row.version = 2;
            row.expires_at = Some(T0 + TTL);
        }),
    ));
    let res = h.service.call(&ada, &id, get("/v1/x")).await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(
        h.refreshes(),
        0,
        "a spent rotating refresh token is never used twice"
    );
    assert_eq!(
        h.http.seen()[0].headers[http::header::AUTHORIZATION],
        "Bearer alice-2"
    );
}

#[tokio::test]
async fn concurrent_calls_on_an_expiring_token_refresh_exactly_once() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0)).await;
    let calls = (0..8).map(|_| h.service.call(&ada, &id, get("/v1/x")));
    for res in futures::future::join_all(calls).await {
        assert_eq!(res.unwrap().status(), 200);
    }
    assert_eq!(h.refreshes(), 1);
    assert_eq!(h.repo.row(&id).version, 2);
}

#[tokio::test]
async fn the_issuing_client_reaches_the_refresher() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0)).await;
    h.service.call(&ada, &id, get("/v1/x")).await.unwrap();
    let configs = h.refresher.configs.lock().unwrap().clone();
    assert_eq!(configs.len(), 1);
    assert_eq!(issuing_client(&configs[0]), Some("acme-client"));
    assert_eq!(
        h.repo.row(&id).config.0.get("client_id"),
        None,
        "the client is passed, not stored in the config"
    );
}

#[tokio::test]
async fn a_refresh_the_provider_revokes_means_reauth_and_tells_macro() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0)).await;
    *h.refresher.plan.lock().unwrap() = RefreshPlan::Revoked;
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::NeedsReauth(id.clone())));
    assert!(h.http.seen().is_empty(), "an expired token isn't sent");
    assert_eq!(h.repo.row(&id).connection.status, Status::NeedsReauth);
    assert_eq!(
        h.events(),
        vec![Event::StatusChanged {
            user: ada.clone(),
            connection: id.clone(),
            status: Status::NeedsReauth,
        }]
    );
    // A connection needing reauth isn't called again.
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::NeedsReauth(id.clone())));
    assert!(h.http.seen().is_empty());
    assert_eq!(h.refreshes(), 1);
}

#[tokio::test]
async fn a_refused_or_failed_refresh_is_unavailable_and_changes_nothing() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0)).await;
    *h.refresher.plan.lock().unwrap() = RefreshPlan::Unavailable;
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::Unavailable));
    let row = h.repo.row(&id);
    assert_eq!(row.connection.status, Status::Active);
    assert_eq!(row.version, 1);
    assert!(h.events().is_empty());
    assert!(h.http.seen().is_empty());
}

#[tokio::test]
async fn a_401_that_survives_a_good_refresh_is_the_providers_answer() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    *h.http.status.lock().unwrap() = Some(401);
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Ok(http::StatusCode::UNAUTHORIZED));
    assert_eq!(h.refreshes(), 1, "exactly one refresh");
    assert_eq!(h.http.seen().len(), 2, "the call and its one retry");
    assert_eq!(h.repo.row(&id).connection.status, Status::Active);
}

#[tokio::test]
async fn a_401_without_a_refresher_means_reauth() {
    let h = Harness::with(Setup {
        refresher: false,
        ..Setup::default()
    });
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0)).await;
    h.http.live.lock().unwrap().clear();
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::NeedsReauth(id.clone())));
    assert_eq!(
        h.http.seen().len(),
        1,
        "sent once: nothing could refresh it early"
    );
}

#[tokio::test]
async fn a_revoked_verdict_means_reauth_without_a_refresh() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    *h.http.status.lock().unwrap() = Some(403);
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::NeedsReauth(id.clone())));
    assert_eq!(h.refreshes(), 0);
}

#[tokio::test]
async fn rate_limits_and_missing_scopes_are_errors_and_change_nothing() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    h.http.script(
        http::Response::builder()
            .status(429)
            .header(http::header::RETRY_AFTER, "42")
            .body(crate::model::Body::default())
            .unwrap(),
    );
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(
        res.map(|r| r.status()),
        Err(Error::RateLimited {
            retry_after_secs: 42
        })
    );
    h.http.script(
        http::Response::builder()
            .status(403)
            .header(
                http::header::WWW_AUTHENTICATE,
                "Bearer error=\"insufficient_scope\"",
            )
            .body(crate::model::Body::default())
            .unwrap(),
    );
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert!(matches!(res, Err(Error::MissingScope { .. })));
    assert_eq!(h.repo.row(&id).connection.status, Status::Active);
    assert_eq!(h.refreshes(), 0);
    assert!(h.events().is_empty());
}

#[tokio::test]
async fn a_provider_503_is_its_answer_passed_through() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    h.http.script(whole(503, "text/plain", "down"));
    let res = h.service.call(&ada, &id, get("/v1/x")).await.unwrap();
    assert_eq!(res.status(), 503);
    assert_eq!(read(res.into_body()).await, "down");
    assert_eq!(h.repo.row(&id).connection.status, Status::Active);
}

#[tokio::test]
async fn another_users_connection_is_not_found_and_nothing_is_sent() {
    let h = Harness::new();
    let id = h.stored(&user("ada"), "c1", "alice-1", None).await;
    let res = h.service.call(&user("ben"), &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::NotFound));
    assert!(h.http.seen().is_empty());
}

#[tokio::test]
async fn a_credential_that_does_not_open_marks_reauth_and_tells_macro() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    h.repo.rows.lock().unwrap().get_mut(&id).unwrap().sealed =
        crate::model::Sealed(b"tampered".to_vec());
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::NeedsReauth(id.clone())));
    assert!(h.http.seen().is_empty());
    assert_eq!(h.repo.row(&id).connection.status, Status::NeedsReauth);
    assert_eq!(
        h.events(),
        vec![Event::StatusChanged {
            user: ada.clone(),
            connection: id.clone(),
            status: Status::NeedsReauth,
        }]
    );
}

#[tokio::test]
async fn a_vault_outage_is_unavailable_and_changes_nothing() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    h.vault.broken.store(true, Ordering::SeqCst);
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::Unavailable));
    assert!(h.http.seen().is_empty());
    let row = h.repo.row(&id);
    assert_eq!((row.connection.status, row.version), (Status::Active, 1));
    assert!(h.events().is_empty());
    h.vault.broken.store(false, Ordering::SeqCst);
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Ok(http::StatusCode::OK));
}

#[tokio::test]
async fn an_early_refresh_that_fails_uses_the_token_until_it_expires() {
    // A provider that is down, and a token with no refresh token.
    for (plan, refresh) in [
        (RefreshPlan::Unavailable, true),
        (RefreshPlan::Revoked, false),
    ] {
        let h = Harness::new();
        let ada = user("ada");
        let id = if refresh {
            h.stored(&ada, "c1", "alice-1", Some(T0 + 60)).await
        } else {
            h.stored_without_refresh(&ada, "c1", "alice-1", Some(T0 + 60))
                .await
        };
        *h.refresher.plan.lock().unwrap() = plan;
        let res = h.service.call(&ada, &id, get("/v1/x")).await;
        assert_eq!(
            res.map(|r| r.status()),
            Ok(http::StatusCode::OK),
            "{plan:?}"
        );
        assert_eq!(h.refreshes(), 1);
        assert_eq!(
            h.http.seen()[0].headers[http::header::AUTHORIZATION],
            "Bearer alice-1"
        );
        let row = h.repo.row(&id);
        assert_eq!((row.connection.status, row.version), (Status::Active, 1));
        assert!(h.events().is_empty());
    }
}

#[tokio::test]
async fn a_401_before_expiry_that_cannot_refresh_means_reauth() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h
        .stored_without_refresh(&ada, "c1", "alice-1", Some(T0 + 1_000))
        .await;
    h.http.live.lock().unwrap().clear();
    *h.refresher.plan.lock().unwrap() = RefreshPlan::Revoked;
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::NeedsReauth(id.clone())));
    assert_eq!(h.repo.row(&id).connection.status, Status::NeedsReauth);
    assert_eq!(h.events().len(), 1);
}

#[tokio::test]
async fn absolute_urls_off_the_lock_and_dot_segments_are_refused_before_anything_is_sent() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    for uri in [
        "https://evil.example/steal",
        "http://files.example.com/x",
        "/v1/../admin",
        "/v1/%2e%2e/admin",
        "/v1/.%2E/admin",
        "/v1/%2e/users",
        "/..",
    ] {
        let res = h.service.call(&ada, &id, get(uri)).await;
        assert!(
            matches!(res, Err(Error::Invalid(_))),
            "{uri}: {:?}",
            res.map(|r| r.status())
        );
    }
    assert!(h.http.seen().is_empty());
    let allowed = format!("https://{ALLOWED_HOST}/download/1");
    let res = h.service.call(&ada, &id, get(&allowed)).await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(h.http.seen()[0].uri, allowed);
}

#[test]
fn dot_segment_check_leaves_ordinary_paths_alone() {
    for ok in [
        "/",
        "/v1/users/me",
        "/v1/a.b/c..d",
        "/v1/%2e%2ex",
        "/.well-known/x",
    ] {
        assert_eq!(refuse_dot_segments(ok), Ok(()), "{ok}");
    }
    assert!(refuse_dot_segments("/v1/..\\admin").is_err());
}

#[tokio::test]
async fn caller_auth_host_hop_by_hop_and_connection_named_headers_never_go_upstream() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    let mut req = get("/v1/x");
    let headers = req.headers_mut();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer macro-user-token".parse().unwrap(),
    );
    headers.insert(http::header::HOST, "evil.example".parse().unwrap());
    for name in HOP_BY_HOP {
        headers.insert(name, "x".parse().unwrap());
    }
    headers.insert(
        http::header::CONNECTION,
        "x-drop-me, X-Drop-Too".parse().unwrap(),
    );
    headers.insert("x-drop-me", "1".parse().unwrap());
    headers.insert("x-drop-too", "2".parse().unwrap());
    headers.insert("x-request-note", "kept".parse().unwrap());
    h.service.call(&ada, &id, req).await.unwrap();
    let seen = &h.http.seen()[0];
    assert_eq!(seen.headers[http::header::AUTHORIZATION], "Bearer alice-1");
    assert!(!seen.headers.contains_key(http::header::HOST));
    for name in HOP_BY_HOP.iter().chain(&["x-drop-me", "x-drop-too"]) {
        assert!(
            !seen.headers.contains_key(*name),
            "{name} reached the vendor"
        );
    }
    assert_eq!(seen.headers["x-request-note"], "kept");
}

#[tokio::test]
async fn every_call_is_audited_without_its_query() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    h.service
        .call(&ada, &id, get("/v1/search?token=secret"))
        .await
        .unwrap();
    let entries = h.audit.0.lock().unwrap().clone();
    assert_eq!(entries.len(), 1);
    let e = &entries[0];
    assert_eq!((e.user.clone(), e.connection.clone()), (ada, id));
    assert_eq!(e.provider.0, "acme");
    assert_eq!(
        (e.method.as_str(), e.host.as_str()),
        ("GET", "api.example.com")
    );
    assert_eq!(e.path, "/v1/search");
    assert_eq!((e.status, e.at), (200, T0));
}

// ---- streaming ----

fn slack_harness() -> (Harness, std::sync::Arc<std::sync::Mutex<Vec<usize>>>) {
    let classify = SlackLike::default();
    let saw = classify.saw.clone();
    let h = Harness::with(Setup {
        classify: Box::new(classify),
        ..Setup::default()
    });
    (h, saw)
}

/// The next chunk if one is ready now; `None` while the stream waits.
fn ready(body: &mut crate::model::Body) -> Option<Bytes> {
    body.frame()
        .now_or_never()
        .map(|f| f.unwrap().unwrap().into_data().unwrap())
}

#[tokio::test]
async fn a_streamed_body_passes_through_chunk_by_chunk_unbuffered() {
    let (h, _) = slack_harness();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    let (feed, res) = streamed("text/event-stream");
    h.http.script(res);
    let res = h
        .service
        .call(&ada, &id, get("/v1/events"))
        .now_or_never()
        .expect("returns at the head, before any body")
        .unwrap();
    let mut body = res.into_body();
    assert!(ready(&mut body).is_none(), "nothing sent yet");
    feed.send(Ok(Bytes::from_static(b"event: one\n\n")))
        .unwrap();
    assert_eq!(ready(&mut body).unwrap(), "event: one\n\n");
    feed.send(Ok(Bytes::from_static(b"event: two\n\n")))
        .unwrap();
    assert_eq!(ready(&mut body).unwrap(), "event: two\n\n");
    drop(body);
    assert!(feed.is_closed(), "dropping the body closes the upstream");
}

#[tokio::test]
async fn a_small_json_error_is_peeked_then_refreshed_and_the_retry_passed_on_unchanged() {
    let (h, saw) = slack_harness();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    h.http.script(whole(
        200,
        "application/json",
        r#"{"ok":false,"error":"token_expired"}"#,
    ));
    h.http
        .script(whole(200, "application/json", r#"{"ok":true,"ts":"1"}"#));
    let req = http::Request::post("/api/chat.postMessage")
        .body(Bytes::from_static(br#"{"channel":"C1"}"#))
        .unwrap();
    let res = h.service.call(&ada, &id, req).await.unwrap();
    assert_eq!(h.refreshes(), 1);
    let sent: Vec<_> = h
        .http
        .seen()
        .iter()
        .map(|s| {
            (
                s.headers[http::header::AUTHORIZATION].clone(),
                s.body.clone(),
            )
        })
        .collect();
    assert_eq!(
        sent,
        vec![
            (
                "Bearer alice-1".parse().unwrap(),
                Bytes::from_static(br#"{"channel":"C1"}"#)
            ),
            (
                "Bearer alice-2".parse().unwrap(),
                Bytes::from_static(br#"{"channel":"C1"}"#)
            ),
        ],
        "the same request body, sent again"
    );
    assert_eq!(*saw.lock().unwrap(), vec![36, 20]);
    assert_eq!(read(res.into_body()).await, r#"{"ok":true,"ts":"1"}"#);
}

#[tokio::test]
async fn a_json_body_with_no_length_or_too_long_is_not_buffered() {
    let (h, saw) = slack_harness();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    let (_no_length, res) = streamed("application/json");
    h.http.script(res);
    let (_too_long, mut res) = streamed("application/json");
    res.headers_mut()
        .insert(http::header::CONTENT_LENGTH, (MAX_PEEK + 1).into());
    h.http.script(res);
    for what in ["no length", "too long"] {
        let res = h.service.call(&ada, &id, get("/v1/x")).now_or_never();
        assert!(matches!(res, Some(Ok(_))), "{what}: not waited for");
    }
    assert_eq!(
        *saw.lock().unwrap(),
        vec![0, 0],
        "classified from the head alone"
    );
}

#[tokio::test]
async fn a_provider_cannot_pose_as_the_service() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    h.http.script(
        http::Response::builder()
            .status(409)
            .header(ERROR_HEADER, "NeedsReauth")
            .header(http::header::TRANSFER_ENCODING, "chunked")
            .header(http::header::CONNECTION, "x-hop")
            .header("x-hop", "1")
            .body(crate::model::Body::default())
            .unwrap(),
    );
    let res = h.service.call(&ada, &id, get("/v1/x")).await.unwrap();
    assert_eq!(res.status(), 409, "the provider's 409 is a response");
    for name in [ERROR_HEADER, "transfer-encoding", "connection", "x-hop"] {
        assert!(!res.headers().contains_key(name), "{name}");
    }
}

#[tokio::test]
async fn a_whole_body_of_known_size_is_peeked_without_a_content_length() {
    let (h, saw) = slack_harness();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    let mut res = whole(
        200,
        "application/json",
        r#"{"ok":false,"error":"invalid_auth"}"#,
    );
    res.headers_mut().remove(http::header::CONTENT_LENGTH);
    h.http.script(res);
    h.http
        .script(whole(200, "application/json", r#"{"ok":true}"#));
    let res = h
        .service
        .call(&ada, &id, get("/api/auth.test"))
        .await
        .unwrap();
    assert_eq!(*saw.lock().unwrap(), vec![35, 11], "both bodies were read");
    assert_eq!(h.refreshes(), 1);
    assert_eq!(read(res.into_body()).await, r#"{"ok":true}"#);
}

#[tokio::test]
async fn a_body_longer_than_its_content_length_is_unavailable() {
    let (h, _) = slack_harness();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    let mut res = whole(200, "application/json", r#"{"ok":true,"x":"long"}"#);
    res.headers_mut()
        .insert(http::header::CONTENT_LENGTH, 5.into());
    h.http.script(res);
    let res = h.service.call(&ada, &id, get("/api/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::Unavailable));
}

#[tokio::test]
async fn a_401_after_an_early_refresh_refreshes_again_from_the_new_version() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", Some(T0)).await;
    h.http.script(
        http::Response::builder()
            .status(401)
            .body(crate::model::Body::default())
            .unwrap(),
    );
    let res = h.service.call(&ada, &id, get("/v1/x")).await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(h.refreshes(), 2, "the early refresh, then one for the 401");
    assert_eq!(h.token_of(&id).await, "alice-3");
    assert_eq!(h.repo.row(&id).version, 3);
}

#[tokio::test]
async fn a_refusal_of_a_credential_already_replaced_marks_nothing() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    *h.http.status.lock().unwrap() = Some(403);
    // A reconnect stores a new credential while the call is out.
    *h.repo.on_get.lock().unwrap() = Some((2, Box::new(|row| row.version += 1)));
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::Unavailable));
    assert_eq!(h.repo.row(&id).connection.status, Status::Active);
    assert!(h.events().is_empty());
}

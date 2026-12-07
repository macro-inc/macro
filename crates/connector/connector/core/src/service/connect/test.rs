use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use url::Url;

use crate::conventions::CONFIRM_PARAM;
use crate::model::{
    ConnectOptions, ConnectSession, ConnectTarget, Error, Event, Input, MacroUserId, ProviderId,
    Scope, Screen, Secret, SessionOutcome, Status, Step,
};
use crate::ports::inbound::{Connect, Connections, HostedFlow, Proxy};
use crate::service::SESSION_PARAM;
use crate::service::testing::{
    ALIAS, Harness, Method, ORIGIN, PROVIDER, Setup, T0, WEB_CALLBACK, get, provider, user,
};

fn options() -> ConnectOptions {
    ConnectOptions {
        scopes: vec![],
        callback_url: Url::parse(WEB_CALLBACK).unwrap(),
    }
}

fn acme() -> ConnectTarget {
    ConnectTarget::Provider(provider())
}

async fn begin(h: &Harness, who: &MacroUserId) -> ConnectSession {
    h.service.begin(who, acme(), options()).await.unwrap()
}

/// Opens the page and returns the authorize URL's query.
async fn to_vendor(h: &Harness, session: &ConnectSession) -> BTreeMap<String, String> {
    match h.service.page(&session.id, Input::Start).await {
        Ok(Screen::Step(Step::Redirect(url))) => url.query_pairs().into_owned().collect(),
        other => panic!("expected a redirect, got {other:?}"),
    }
}

/// The vendor's answer: `code` for `account`'s token, the `state` echoed.
fn back(at: &BTreeMap<String, String>, code: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("code".to_owned(), code.to_owned()),
        ("state".to_owned(), at["state"].clone()),
    ])
}

/// The query of Macro's callback the flow ended on.
fn landing(screen: &Screen) -> Vec<(String, String)> {
    match screen {
        Screen::Done { redirect } => {
            let mut bare = redirect.clone();
            bare.set_query(None);
            assert_eq!(bare.as_str(), WEB_CALLBACK);
            redirect.query_pairs().into_owned().collect()
        }
        other => panic!("expected the flow to end, got {other:?}"),
    }
}

/// A failed flow: back to Macro with only the session ID.
fn assert_back_to_macro(screen: &Screen, session: &ConnectSession) {
    assert_eq!(
        landing(screen),
        vec![(SESSION_PARAM.to_owned(), session.id.0.clone())]
    );
}

/// A finished flow: back to Macro with the session ID and a confirm code,
/// nothing else. Returns the code.
fn landed(screen: &Screen, session: &ConnectSession) -> String {
    match landing(screen).as_slice() {
        [(s, id), (c, code)] if s == SESSION_PARAM && c == CONFIRM_PARAM => {
            assert_eq!(id, &session.id.0);
            assert!(code.len() >= 32, "{code}");
            code.clone()
        }
        other => panic!("expected session and confirm, got {other:?}"),
    }
}

/// A whole flow through the vendor; returns the session and confirm code,
/// with nothing stored yet.
async fn park(h: &Harness, who: &MacroUserId, code: &str) -> (ConnectSession, String) {
    let session = begin(h, who).await;
    let at = to_vendor(h, &session).await;
    let screen = h.service.callback(back(&at, code)).await.unwrap();
    let confirm = landed(&screen, &session);
    (session, confirm)
}

async fn connect(h: &Harness, who: &MacroUserId, code: &str) -> crate::model::Connection {
    let (session, confirm) = park(h, who, code).await;
    assert!(matches!(
        h.service.session(who, &session.id).await,
        Ok(SessionOutcome::Pending)
    ));
    let conn = h.service.confirm(who, &session.id, &confirm).await.unwrap();
    match h.service.session(who, &session.id).await {
        Ok(SessionOutcome::Connected(c)) => {
            assert_eq!(c, conn);
            c
        }
        other => panic!("expected Connected, got {other:?}"),
    }
}

#[tokio::test]
async fn begin_makes_a_session_on_the_hosted_page() {
    let h = Harness::new();
    let session = begin(&h, &user("ada")).await;
    assert_eq!(
        session.url.as_str(),
        format!("{ORIGIN}/connect/{}", session.id.0)
    );
    assert_eq!(session.expires_at, T0 + h.service.config.session_ttl_secs);
    let stored = h.sessions.get(&session.id);
    assert_eq!(
        stored.scopes,
        vec![Scope("read".into())],
        "the definition's scopes"
    );
    assert!(matches!(stored.outcome, SessionOutcome::Pending));
}

/// A local run behind dev's state forward: the page is the local run's, the
/// vendor still gets the public origin's (or alias's) callback.
#[tokio::test]
async fn a_hosted_origin_moves_only_the_page() {
    const LOCAL: &str = "https://laptop.example.ts.net:18080";
    let h = Harness::with(Setup {
        hosted_origin: Some(Url::parse(LOCAL).unwrap()),
        ..Setup::default()
    });
    let session = begin(&h, &user("ada")).await;
    assert_eq!(
        session.url.as_str(),
        format!("{LOCAL}/connect/{}", session.id.0)
    );
    let at = to_vendor(&h, &session).await;
    assert_eq!(at["redirect_uri"], format!("{ORIGIN}/v1/oauth/callback"));
    let screen = h.service.callback(back(&at, "alice-1")).await.unwrap();
    landed(&screen, &session);
    let installed = BTreeMap::from([("code".to_owned(), "alice-1".to_owned())]);
    match h.service.callback(installed).await {
        Ok(Screen::Done { redirect }) => {
            assert_eq!(redirect.as_str(), format!("{ORIGIN}/installed"))
        }
        other => panic!("{other:?}"),
    }

    let aliased = Harness::with(Setup {
        hosted_origin: Some(Url::parse(LOCAL).unwrap()),
        alias_for_acme: true,
        ..Setup::default()
    });
    let at = to_vendor(&aliased, &begin(&aliased, &user("ada")).await).await;
    assert_eq!(at["redirect_uri"], format!("{ALIAS}/v1/oauth/callback"));
}

#[tokio::test]
async fn begin_refuses_bad_callbacks_bad_scopes_and_unknown_providers() {
    let h = Harness::new();
    let ada = user("ada");
    for bad in [
        "https://evil.example/app/done",
        "https://web.example.com.evil.example/app/done",
        "http://web.example.com/app/done",
        "https://web.example.com:8443/app/done",
    ] {
        let opts = ConnectOptions {
            scopes: vec![],
            callback_url: Url::parse(bad).unwrap(),
        };
        let res = h.service.begin(&ada, acme(), opts).await;
        assert!(matches!(res, Err(Error::Invalid(_))), "{bad}: {res:?}");
    }
    for scope in ["read write", "", "read\twrite"] {
        let opts = ConnectOptions {
            scopes: vec![Scope(scope.into())],
            ..options()
        };
        let res = h.service.begin(&ada, acme(), opts).await;
        assert!(matches!(res, Err(Error::Invalid(_))), "{scope:?}: {res:?}");
    }
    let res = h
        .service
        .begin(
            &ada,
            ConnectTarget::Provider(ProviderId("nope".into())),
            options(),
        )
        .await;
    assert!(matches!(res, Err(Error::NotFound)), "{res:?}");
    assert!(h.sessions.sessions.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_callers_scopes_replace_the_definitions() {
    let h = Harness::new();
    let opts = ConnectOptions {
        scopes: vec![Scope("files:write".into())],
        ..options()
    };
    let session = h.service.begin(&user("ada"), acme(), opts).await.unwrap();
    to_vendor(&h, &session).await;
    assert_eq!(
        h.connect.scopes.lock().unwrap().last().cloned(),
        Some(vec![Scope("files:write".into())])
    );
}

#[tokio::test]
async fn a_whole_oauth_flow_stores_reports_and_lands_with_only_the_session() {
    let h = Harness::new();
    let ada = user("ada");
    let conn = connect(&h, &ada, "alice-1").await;
    assert_eq!(
        (conn.user.clone(), conn.provider.0.as_str()),
        (ada.clone(), PROVIDER)
    );
    assert_eq!(conn.account.id.0, "alice");
    assert_eq!(conn.status, Status::Active);
    assert_eq!(conn.scopes, vec![Scope("read".into())], "what was granted");
    let row = h.repo.row(&conn.id);
    assert_eq!(
        row.client.as_ref().map(|c| c.0.as_str()),
        Some("acme-client")
    );
    assert_eq!(
        row.config.0.get("seen_by_identify").map(String::as_str),
        Some("yes")
    );
    assert_eq!(h.token_of(&conn.id).await, "alice-1");
    assert_eq!(h.events(), vec![Event::Connected(conn.clone())]);
    assert_eq!(h.service.get(&ada, &conn.id).await, Ok(conn.clone()));
    let callbacks = h.connect.callbacks.lock().unwrap().clone();
    assert!(
        callbacks
            .iter()
            .all(|c| c.as_str() == format!("{ORIGIN}/v1/oauth/callback"))
    );
    // The stored connection works.
    let res = h.service.call(&ada, &conn.id, get("/v1/x")).await.unwrap();
    assert_eq!(res.status(), 200);
}

#[tokio::test]
async fn a_provider_an_alias_holds_the_callback_for_gets_the_alias_callback() {
    let h = Harness::with(Setup {
        alias_for_acme: true,
        ..Setup::default()
    });
    let at = to_vendor(&h, &begin(&h, &user("ada")).await).await;
    assert_eq!(at["redirect_uri"], format!("{ALIAS}/v1/oauth/callback"));
}

#[tokio::test]
async fn reconnecting_an_account_keeps_its_connection_and_another_account_gets_its_own() {
    let h = Harness::new();
    let ada = user("ada");
    let first = connect(&h, &ada, "alice-1").await;
    h.repo
        .rows
        .lock()
        .unwrap()
        .get_mut(&first.id)
        .unwrap()
        .connection
        .status = Status::NeedsReauth;
    let again = connect(&h, &ada, "alice-7").await;
    assert_eq!(again.id, first.id);
    assert_eq!(again.status, Status::Active);
    assert_eq!(
        h.token_of(&first.id).await,
        "alice-7",
        "sealed for the kept ID"
    );
    assert_eq!(
        h.repo.row(&first.id).version,
        2,
        "found before storing: sealed once, no second swap"
    );
    let other = connect(&h, &ada, "bob-1").await;
    assert_ne!(other.id, first.id);
    assert_eq!(h.service.list(&ada).await.unwrap().len(), 2);
}

#[tokio::test]
async fn a_forged_state_is_refused_and_spends_nothing() {
    let h = Harness::new();
    let ada = user("ada");
    let session = begin(&h, &ada).await;
    let at = to_vendor(&h, &session).await;
    let mut forged = back(&at, "alice-1");
    let state = forged["state"].clone();
    forged.insert("state".into(), format!("{}X", &state[..state.len() - 1]));
    let res = h.service.callback(forged).await;
    assert!(matches!(res, Err(Error::Invalid(_))), "{res:?}");
    assert_eq!(h.connect.exchanges.load(Ordering::SeqCst), 0);
    assert!(matches!(
        h.service.session(&ada, &session.id).await,
        Ok(SessionOutcome::Pending)
    ));
    // The real callback still parks the grant, once.
    let screen = h.service.callback(back(&at, "alice-1")).await.unwrap();
    let confirm = landed(&screen, &session);
    let replay = h.service.callback(back(&at, "alice-1")).await;
    assert!(matches!(replay, Err(Error::Invalid(_))), "{replay:?}");
    let reopened = h.service.page(&session.id, Input::Start).await;
    assert!(matches!(reopened, Err(Error::Invalid(_))), "{reopened:?}");
    h.service
        .confirm(&ada, &session.id, &confirm)
        .await
        .unwrap();
    let replay = h.service.callback(back(&at, "alice-1")).await;
    assert!(matches!(replay, Err(Error::NotFound)), "{replay:?}");
    let reopened = h.service.page(&session.id, Input::Start).await;
    assert!(matches!(reopened, Err(Error::NotFound)), "{reopened:?}");
    assert_eq!(h.connect.exchanges.load(Ordering::SeqCst), 1);
    assert_eq!(h.events().len(), 1);
}

#[tokio::test]
async fn a_state_before_any_redirect_or_naming_no_session_is_refused() {
    let h = Harness::new();
    let session = begin(&h, &user("ada")).await;
    let q = BTreeMap::from([
        ("code".to_owned(), "alice-1".to_owned()),
        ("state".to_owned(), format!("{}.whatever", session.id.0)),
    ]);
    assert!(matches!(
        h.service.callback(q).await,
        Err(Error::Invalid(_))
    ));
    let q = BTreeMap::from([("state".to_owned(), "no-separator".to_owned())]);
    assert!(matches!(
        h.service.callback(q).await,
        Err(Error::Invalid(_))
    ));
    let q = BTreeMap::from([("state".to_owned(), "sess_404.x".to_owned())]);
    assert!(matches!(h.service.callback(q).await, Err(Error::NotFound)));
    assert_eq!(h.connect.exchanges.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_declined_consent_fails_the_session_and_lands_with_only_the_session() {
    let h = Harness::new();
    let ada = user("ada");
    let session = begin(&h, &ada).await;
    let at = to_vendor(&h, &session).await;
    let declined = BTreeMap::from([
        ("error".to_owned(), "access_denied".to_owned()),
        ("state".to_owned(), at["state"].clone()),
    ]);
    let screen = h.service.callback(declined).await.unwrap();
    assert_back_to_macro(&screen, &session);
    assert!(matches!(
        h.service.session(&ada, &session.id).await,
        Ok(SessionOutcome::Failed { reason }) if reason == "the provider refused the connection"
    ));
    assert!(h.repo.rows.lock().unwrap().is_empty());
    assert!(h.events().is_empty());
}

#[tokio::test]
async fn an_expired_session_refuses_its_page_and_callback_and_reports_expired() {
    let h = Harness::new();
    let ada = user("ada");
    let session = begin(&h, &ada).await;
    let at = to_vendor(&h, &session).await;
    h.set_now(session.expires_at);
    assert!(
        h.service.page(&session.id, Input::Start).await.is_ok(),
        "usable through its expiry second"
    );
    h.set_now(session.expires_at + 1);
    let res = h.service.callback(back(&at, "alice-1")).await;
    assert!(
        matches!(res, Err(Error::Invalid(_) | Error::NotFound)),
        "{res:?}"
    );
    let res = h.service.page(&session.id, Input::Start).await;
    assert!(
        matches!(res, Err(Error::Invalid(_) | Error::NotFound)),
        "{res:?}"
    );
    assert!(matches!(
        h.service.session(&ada, &session.id).await,
        Ok(SessionOutcome::Expired)
    ));
    assert_eq!(h.connect.exchanges.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn session_reports_expired_for_an_overdue_pending_session() {
    let h = Harness::new();
    let ada = user("ada");
    let session = begin(&h, &ada).await;
    h.set_now(session.expires_at + 1);
    assert!(matches!(
        h.service.session(&ada, &session.id).await,
        Ok(SessionOutcome::Expired)
    ));
}

#[tokio::test]
async fn another_user_cannot_read_a_session() {
    let h = Harness::new();
    let session = begin(&h, &user("ada")).await;
    assert!(matches!(
        h.service.session(&user("ben"), &session.id).await,
        Err(Error::NotFound)
    ));
}

#[tokio::test]
async fn a_stateless_code_callback_is_the_installed_page_and_exchanges_nothing() {
    let h = Harness::new();
    let q = BTreeMap::from([("code".to_owned(), "alice-1".to_owned())]);
    match h.service.callback(q).await {
        Ok(Screen::Done { redirect }) => {
            assert_eq!(redirect.as_str(), format!("{ORIGIN}/installed"))
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(h.connect.exchanges.load(Ordering::SeqCst), 0);
    assert!(h.http.seen().is_empty());
    let empty = h.service.callback(BTreeMap::new()).await;
    assert!(matches!(empty, Err(Error::Invalid(_))));
}

#[tokio::test]
async fn a_typed_key_identify_refuses_is_asked_for_again_with_a_reason() {
    let h = Harness::with(Setup {
        method: Method::KeyForm,
        ..Setup::default()
    });
    let ada = user("ada");
    let session = begin(&h, &ada).await;
    let fields = match h.service.page(&session.id, Input::Start).await {
        Ok(Screen::Step(Step::Form(fields))) => fields,
        other => panic!("expected the form, got {other:?}"),
    };
    assert!(fields.iter().all(|f| f.note.is_none()));
    let form = |key: &str| Input::Form(BTreeMap::from([("key".to_owned(), Secret(key.into()))]));

    match h.service.page(&session.id, form("mistyped-1")).await {
        Ok(Screen::Step(Step::Form(again))) => {
            let key = again.iter().find(|f| f.name == "key").unwrap();
            let workspace = again.iter().find(|f| f.name == "workspace").unwrap();
            assert_eq!(workspace.note, None, "only the secret field is refused");
            assert!(key.note.as_deref().is_some_and(|n| !n.is_empty()));
            assert!(
                !key.note.as_deref().unwrap_or_default().contains("mistyped"),
                "the note never quotes what was typed"
            );
        }
        other => panic!("expected the form again, got {other:?}"),
    }
    assert!(h.repo.rows.lock().unwrap().is_empty(), "never stored");
    assert!(matches!(
        h.service.session(&ada, &session.id).await,
        Ok(SessionOutcome::Pending)
    ));

    h.http.make_live("alice-1");
    let screen = h.service.page(&session.id, form("alice-1")).await.unwrap();
    let confirm = landed(&screen, &session);
    assert!(h.repo.rows.lock().unwrap().is_empty(), "parked, not stored");
    let again = h.service.page(&session.id, form("alice-1")).await;
    assert!(matches!(again, Err(Error::Invalid(_))), "{again:?}");
    h.service
        .confirm(&ada, &session.id, &confirm)
        .await
        .unwrap();
    assert!(matches!(
        h.service.session(&ada, &session.id).await,
        Ok(SessionOutcome::Connected(_))
    ));
}

#[tokio::test]
async fn a_callback_through_the_page_is_refused() {
    let h = Harness::new();
    let session = begin(&h, &user("ada")).await;
    let at = to_vendor(&h, &session).await;
    let res = h
        .service
        .page(&session.id, Input::Callback(back(&at, "alice-1")))
        .await;
    assert!(matches!(res, Err(Error::Invalid(_))));
    assert_eq!(h.connect.exchanges.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn providers_are_the_catalogs() {
    let h = Harness::new();
    let listed = h.service.providers().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, provider());
}

#[tokio::test]
async fn a_form_the_method_refuses_is_an_error_and_the_session_stays_pending() {
    let h = Harness::with(Setup {
        method: Method::KeyForm,
        ..Setup::default()
    });
    let ada = user("ada");
    let session = begin(&h, &ada).await;
    h.service.page(&session.id, Input::Start).await.unwrap();
    let res = h
        .service
        .page(&session.id, Input::Form(BTreeMap::new()))
        .await;
    assert!(matches!(res, Err(Error::Invalid(_))), "{res:?}");
    assert!(matches!(
        h.service.session(&ada, &session.id).await,
        Ok(SessionOutcome::Pending)
    ));
}

#[tokio::test]
async fn an_account_stored_by_a_racing_connect_is_resealed_for_its_kept_id() {
    let h = Harness::new();
    let ada = user("ada");
    let first = connect(&h, &ada, "alice-1").await;
    h.repo
        .hide_from_list
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let again = connect(&h, &ada, "alice-2").await;
    assert_eq!(again.id, first.id, "the repo kept the ID");
    assert_eq!(
        h.token_of(&first.id).await,
        "alice-2",
        "the credential opens under the kept ID"
    );
}

#[test]
fn state_comparison_is_exact() {
    use super::same;
    assert!(same("sess.abc", "sess.abc"));
    assert!(!same("ab", "ba"), "differences must not cancel out");
    assert!(!same("sess.abc", "sess.abd"));
    assert!(!same("sess.abc", "sess.ab"));
    assert!(!same("", "x"));
}

#[tokio::test]
async fn a_confirm_that_loses_the_finish_still_reports_its_connection() {
    let h = Harness::new();
    let ada = user("ada");
    let (session, confirm) = park(&h, &ada, "alice-1").await;
    // Another request finishes the session between this one's checks and
    // its finish.
    h.sessions.refuse_finish.store(true, Ordering::SeqCst);
    let conn = h
        .service
        .confirm(&ada, &session.id, &confirm)
        .await
        .unwrap();
    assert_eq!(h.repo.row(&conn.id).connection, conn);
    let connected: Vec<_> = h
        .events()
        .into_iter()
        .filter(|e| matches!(e, Event::Connected(_)))
        .collect();
    assert_eq!(
        connected.len(),
        1,
        "Macro hears of the stored connection once"
    );
    assert_eq!(h.repo.rows.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_failure_that_loses_the_finish_still_goes_back_to_macro() {
    let h = Harness::new();
    let ada = user("ada");
    let session = begin(&h, &ada).await;
    let at = to_vendor(&h, &session).await;
    h.sessions.refuse_finish.store(true, Ordering::SeqCst);
    let declined = BTreeMap::from([
        ("error".to_owned(), "access_denied".to_owned()),
        ("state".to_owned(), at["state"].clone()),
    ]);
    let screen = h.service.callback(declined).await.unwrap();
    assert_back_to_macro(&screen, &session);
}

#[tokio::test]
async fn a_callback_consumes_its_state_so_a_second_one_is_refused_before_any_exchange() {
    let h = Harness::new();
    let ada = user("ada");
    let session = begin(&h, &ada).await;
    let at = to_vendor(&h, &session).await;
    // The first callback can't finish the session, so it stays pending: only
    // the consumed state stands between a second callback and the code.
    h.sessions.refuse_finish.store(true, Ordering::SeqCst);
    h.service.callback(back(&at, "alice-1")).await.unwrap();
    assert_eq!(h.connect.exchanges.load(Ordering::SeqCst), 1);
    let again = h.service.callback(back(&at, "alice-1")).await;
    assert!(matches!(again, Err(Error::Invalid(_))), "{again:?}");
    assert_eq!(
        h.connect.exchanges.load(Ordering::SeqCst),
        1,
        "no second token request"
    );
}

// ---------- Confirm: a flow is bound to the user who started it ----------

#[tokio::test]
async fn a_finished_flow_parks_its_grant_until_the_user_who_began_it_confirms() {
    let h = Harness::new();
    let ada = user("ada");
    let (session, confirm) = park(&h, &ada, "alice-1").await;
    assert!(h.repo.rows.lock().unwrap().is_empty(), "nothing stored");
    assert!(h.events().is_empty(), "nothing published");
    assert!(matches!(
        h.service.session(&ada, &session.id).await,
        Ok(SessionOutcome::Pending)
    ));
    let state = h.sessions.get(&session.id).state.0;
    assert!(
        !String::from_utf8_lossy(&state).contains(&confirm),
        "the session keeps only the code's digest"
    );

    let conn = h
        .service
        .confirm(&ada, &session.id, &confirm)
        .await
        .unwrap();
    assert_eq!(conn.user, ada);
    assert_eq!(conn.account.id.0, "alice");
    assert_eq!(conn.scopes, vec![Scope("read".into())]);
    assert_eq!(h.token_of(&conn.id).await, "alice-1");
    let row = h.repo.row(&conn.id);
    assert_eq!(
        row.client.as_ref().map(|c| c.0.as_str()),
        Some("acme-client")
    );
    assert_eq!(
        row.config.0.get("seen_by_identify").map(String::as_str),
        Some("yes")
    );
    assert_eq!(h.events(), vec![Event::Connected(conn.clone())]);
    assert!(matches!(
        h.service.session(&ada, &session.id).await,
        Ok(SessionOutcome::Connected(c)) if c == conn
    ));
    assert!(
        h.sessions.get(&session.id).state.0.is_empty()
            || !String::from_utf8_lossy(&h.sessions.get(&session.id).state.0).contains("alice-1"),
        "the parked credential is gone from the session"
    );
}

#[tokio::test]
async fn a_forwarded_link_finished_in_another_browser_stores_nothing_for_its_sender() {
    let h = Harness::new();
    let (mallory, ada) = (user("mallory"), user("ada"));
    // Mallory begins and forwards the link; Ada finishes it with her account.
    let (session, confirm) = park(&h, &mallory, "alice-1").await;
    // Ada's browser lands on Macro signed in as Ada, which confirms as Ada.
    let res = h.service.confirm(&ada, &session.id, &confirm).await;
    assert!(matches!(res, Err(Error::NotFound)), "{res:?}");
    assert!(h.repo.rows.lock().unwrap().is_empty());
    assert!(h.events().is_empty());
    assert!(matches!(
        h.service.session(&mallory, &session.id).await,
        Ok(SessionOutcome::Pending)
    ));
    // Without the code, Mallory gets nothing either.
    let res = h.service.confirm(&mallory, &session.id, "guess").await;
    assert!(matches!(res, Err(Error::Invalid(_))), "{res:?}");
    assert!(h.repo.rows.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_wrong_code_is_invalid_and_the_right_one_still_works_once() {
    let h = Harness::new();
    let ada = user("ada");
    let (session, confirm) = park(&h, &ada, "alice-1").await;
    let mut wrong = confirm.clone();
    wrong.pop();
    wrong.push('X');
    for bad in [wrong.as_str(), "", &confirm[..confirm.len() - 1]] {
        let res = h.service.confirm(&ada, &session.id, bad).await;
        assert!(matches!(res, Err(Error::Invalid(_))), "{bad:?}: {res:?}");
    }
    assert!(h.repo.rows.lock().unwrap().is_empty());
    let conn = h
        .service
        .confirm(&ada, &session.id, &confirm)
        .await
        .unwrap();
    let reused = h.service.confirm(&ada, &session.id, &confirm).await;
    assert!(matches!(reused, Err(Error::Invalid(_))), "{reused:?}");
    let other = h.service.confirm(&user("ben"), &session.id, &confirm).await;
    assert!(matches!(other, Err(Error::NotFound)), "{other:?}");
    assert_eq!(h.events(), vec![Event::Connected(conn)], "published once");
    assert_eq!(h.repo.rows.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_spent_grant_is_refused_even_before_the_session_finishes() {
    let h = Harness::new();
    let ada = user("ada");
    let (session, confirm) = park(&h, &ada, "alice-1").await;
    // The first confirm can't finish the session, so it stays pending.
    h.sessions.refuse_finish.store(true, Ordering::SeqCst);
    h.service
        .confirm(&ada, &session.id, &confirm)
        .await
        .unwrap();
    let again = h.service.confirm(&ada, &session.id, &confirm).await;
    assert!(matches!(again, Err(Error::Invalid(_))), "{again:?}");
    let page = h.service.page(&session.id, Input::Start).await;
    assert!(matches!(page, Err(Error::Invalid(_))), "{page:?}");
    assert_eq!(h.events().len(), 1);
}

#[tokio::test]
async fn confirm_needs_a_parked_live_session() {
    let h = Harness::new();
    let ada = user("ada");
    // Before the vendor answered: nothing is parked.
    let session = begin(&h, &ada).await;
    let at = to_vendor(&h, &session).await;
    let early = h.service.confirm(&ada, &session.id, "anything").await;
    assert!(matches!(early, Err(Error::NotFound)), "{early:?}");
    let unknown = h
        .service
        .confirm(&ada, &crate::model::SessionId("sess_404".into()), "x")
        .await;
    assert!(matches!(unknown, Err(Error::NotFound)), "{unknown:?}");

    // Parked, then overdue: expired, and nothing stored.
    let screen = h.service.callback(back(&at, "alice-1")).await.unwrap();
    let confirm = landed(&screen, &session);
    h.set_now(session.expires_at + 1);
    let late = h.service.confirm(&ada, &session.id, &confirm).await;
    assert!(matches!(late, Err(Error::NotFound)), "{late:?}");
    assert!(matches!(
        h.service.session(&ada, &session.id).await,
        Ok(SessionOutcome::Expired)
    ));
    let late = h.service.confirm(&ada, &session.id, &confirm).await;
    assert!(matches!(late, Err(Error::NotFound)), "{late:?}");
    assert!(h.repo.rows.lock().unwrap().is_empty());
    assert!(h.events().is_empty());
}

#[tokio::test]
async fn reconnecting_through_confirm_keeps_the_connection_id() {
    let h = Harness::new();
    let ada = user("ada");
    let first = connect(&h, &ada, "alice-1").await;
    let (session, confirm) = park(&h, &ada, "alice-7").await;
    assert_eq!(
        h.token_of(&first.id).await,
        "alice-1",
        "untouched until confirmed"
    );
    let again = h
        .service
        .confirm(&ada, &session.id, &confirm)
        .await
        .unwrap();
    assert_eq!(again.id, first.id);
    assert_eq!(h.token_of(&first.id).await, "alice-7");
}

#[test]
fn a_parked_credential_keeps_every_shape() {
    use super::parked::KeptCredential;
    use crate::model::Credential;
    let all = [
        Credential::Token {
            access: Secret("a".into()),
            refresh: Some(Secret("r".into())),
            expires_at: Some(9),
        },
        Credential::Key(Secret("k".into())),
        Credential::Basic {
            username: "u".into(),
            password: Secret("p".into()),
        },
        Credential::SigningSecret {
            key_id: "kid".into(),
            secret: Secret("s".into()),
        },
        Credential::ClientCredentials {
            client_id: "c".into(),
            client_secret: Secret("cs".into()),
            token: Some((Secret("t".into()), 7)),
        },
    ];
    for c in all {
        let json = serde_json::to_vec(&KeptCredential::from(&c)).unwrap();
        let back: Credential = serde_json::from_slice::<KeptCredential>(&json)
            .unwrap()
            .into();
        let shape = |c: &Credential| match c {
            Credential::Token {
                access,
                refresh,
                expires_at,
            } => format!(
                "token {} {:?} {expires_at:?}",
                access.0,
                refresh.as_ref().map(|r| &r.0)
            ),
            Credential::Key(k) => format!("key {}", k.0),
            Credential::Basic { username, password } => format!("basic {username} {}", password.0),
            Credential::SigningSecret { key_id, secret } => format!("sig {key_id} {}", secret.0),
            Credential::ClientCredentials {
                client_id,
                client_secret,
                token,
            } => format!(
                "cc {client_id} {} {:?}",
                client_secret.0,
                token.as_ref().map(|(t, at)| (&t.0, at))
            ),
        };
        assert_eq!(shape(&back), shape(&c));
    }
}

/// Every span name and field value, and every event field, as text, for
/// the thread that turned capturing on. Installed as the global default:
/// a scoped default races other tests' threads for callsite interest.
struct Capture;

thread_local! {
    static CAPTURED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

static SPAN_IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Captures this thread's spans and logs until the returned text is read.
fn capture() {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        tracing::subscriber::set_global_default(Capture).unwrap();
    });
    CAPTURED.with(|c| *c.borrow_mut() = Some(String::new()));
}

fn captured() -> String {
    CAPTURED.with(|c| c.borrow_mut().take()).unwrap_or_default()
}

fn append(f: impl FnOnce(&mut String)) {
    CAPTURED.with(|c| {
        if let Some(text) = c.borrow_mut().as_mut() {
            f(text)
        }
    });
}

struct Fields<'a>(&'a mut String);

impl tracing::field::Visit for Fields<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.push_str(&format!(" {}={value:?}", field.name()));
    }
}

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        append(|text| {
            text.push_str(&format!("\nspan {}", span.metadata().name()));
            span.record(&mut Fields(text));
        });
        tracing::span::Id::from_u64(SPAN_IDS.fetch_add(1, Ordering::SeqCst))
    }
    fn record(&self, _: &tracing::span::Id, values: &tracing::span::Record<'_>) {
        append(|text| values.record(&mut Fields(text)));
    }
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        append(|text| {
            text.push_str(&format!("\nevent {}", event.metadata().name()));
            event.record(&mut Fields(text));
        });
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[tokio::test]
async fn neither_the_code_nor_the_session_id_reaches_a_span_or_log() {
    capture();
    let h = Harness::new();
    let ada = user("ada");
    let (session, confirm) = park(&h, &ada, "alice-1").await;
    let _ = h.service.page(&session.id, Input::Start).await;
    let _ = h.service.confirm(&user("ben"), &session.id, &confirm).await;
    let _ = h.service.confirm(&ada, &session.id, "wrong").await;
    h.service
        .confirm(&ada, &session.id, &confirm)
        .await
        .unwrap();
    let _ = h.service.confirm(&ada, &session.id, &confirm).await;
    let text = captured();
    for seen in [
        "connector.connect",
        "connector.page",
        "connector.callback",
        "connector.confirm",
        "connector.confirm_refused",
    ] {
        assert!(text.contains(seen), "{seen} missing from: {text}");
    }
    assert!(!text.contains(&confirm), "the code leaked: {text}");
    assert!(
        !text.contains(&session.id.0),
        "the session ID leaked: {text}"
    );
    assert!(text.contains(&crate::conventions::session_tag(&session.id)));
}

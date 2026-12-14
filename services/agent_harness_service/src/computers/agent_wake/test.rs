use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use hosted_runtimes_core::operator::AgentWake;
use hosted_runtimes_core::service::ComputerError;
use macro_user_id::user_id::MacroUserIdStr;
use tokio::sync::Notify;
use tower::ServiceExt as _;
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::ports::NoBotAuthorizer,
    macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
};

use super::{AgentWaker, CoalescedWaker, WakeCause, router};

const ADA: &str = "macro|ada@example.com";

/// No person signs in: only the internal key gets through.
#[derive(Clone)]
struct NoSessions;

impl macro_authorization_core::ports::JwtValidator for NoSessions {
    fn validate_credential(
        &self,
        _: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        Err(rootcause::Report::new(
            macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
        ))
    }
}

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(ADA.to_owned()).unwrap()
}

/// Answers its outcomes in turn and says when each call finished; when
/// gated, says each call started and holds it until released.
struct FakeWaker {
    outcomes: Mutex<Vec<Result<AgentWake, ComputerError>>>,
    calls: Mutex<u32>,
    gate: Option<(Arc<Notify>, Arc<Notify>)>,
    finished: Notify,
}

impl FakeWaker {
    fn answering(outcomes: Vec<Result<AgentWake, ComputerError>>) -> Arc<Self> {
        Arc::new(Self {
            outcomes: Mutex::new(outcomes),
            calls: Mutex::new(0),
            gate: None,
            finished: Notify::new(),
        })
    }

    fn gated(
        outcomes: Vec<Result<AgentWake, ComputerError>>,
    ) -> (Arc<Self>, Arc<Notify>, Arc<Notify>) {
        let (started, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        let waker = Arc::new(Self {
            outcomes: Mutex::new(outcomes),
            calls: Mutex::new(0),
            gate: Some((Arc::clone(&started), Arc::clone(&release))),
            finished: Notify::new(),
        });
        (waker, started, release)
    }

    fn calls(&self) -> u32 {
        *self.calls.lock().unwrap()
    }
}

impl AgentWaker for FakeWaker {
    async fn wake_agent(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<AgentWake, ComputerError> {
        assert_eq!(agent.as_ref(), ADA);
        *self.calls.lock().unwrap() += 1;
        if let Some((started, release)) = &self.gate {
            started.notify_one();
            release.notified().await;
        }
        let outcome = self.outcomes.lock().unwrap().remove(0);
        self.finished.notify_one();
        outcome
    }
}

#[tokio::test]
async fn wakes_while_one_is_in_flight_share_it() {
    let (waker, started, release) =
        FakeWaker::gated(vec![Ok(AgentWake::Woken), Ok(AgentWake::Awake)]);
    let coalesced = Arc::new(CoalescedWaker::new(Arc::clone(&waker)));
    let first = tokio::spawn({
        let coalesced = Arc::clone(&coalesced);
        async move { coalesced.wake(&ada(), WakeCause::ChannelMessage).await }
    });
    started.notified().await;
    let agent = ada();
    // Joined while the first is in flight, then the first is let go.
    let (second, ()) = tokio::join!(coalesced.wake(&agent, WakeCause::MailReceived), async {
        release.notify_one();
    });
    assert_eq!(first.await.unwrap().unwrap(), AgentWake::Woken);
    assert_eq!(second.unwrap(), AgentWake::Woken);
    assert_eq!(waker.calls(), 1);
    // Finished, it isn't remembered: the computer may hibernate again.
    let (_, third) = tokio::join!(
        async { release.notify_one() },
        coalesced.wake(&agent, WakeCause::Mention)
    );
    assert_eq!(third.unwrap(), AgentWake::Awake);
    assert_eq!(waker.calls(), 2);
}

#[tokio::test]
async fn a_caller_that_gives_up_does_not_abandon_the_wake() {
    let (waker, started, release) = FakeWaker::gated(vec![Ok(AgentWake::Woken)]);
    let coalesced = Arc::new(CoalescedWaker::new(Arc::clone(&waker)));
    let caller = tokio::spawn({
        let coalesced = Arc::clone(&coalesced);
        async move { coalesced.wake(&ada(), WakeCause::ChannelMessage).await }
    });
    started.notified().await;
    caller.abort();
    release.notify_one();
    // The operator's wake still runs to its end.
    waker.finished.notified().await;
    assert!(waker.outcomes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_failed_wake_is_tried_again() {
    let waker = FakeWaker::answering(vec![
        Err(ComputerError::Internal(rootcause::report!("down"))),
        Ok(AgentWake::Waiting),
    ]);
    let coalesced = CoalescedWaker::new(Arc::clone(&waker));
    assert!(
        coalesced
            .wake(&ada(), WakeCause::ChannelMessage)
            .await
            .is_err()
    );
    let retried = coalesced.wake(&ada(), WakeCause::ChannelMessage).await;
    assert_eq!(retried.unwrap(), AgentWake::Waiting);
    assert_eq!(waker.calls(), 2);
}

fn app(waker: Arc<FakeWaker>) -> axum::Router {
    let authorization = MacroAuthorizationServiceImpl::new(
        NoSessions,
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    router(
        Arc::new(CoalescedWaker::new(waker)),
        MacroAuthorizationState::new(Arc::new(authorization)),
    )
}

async fn call(
    app: axum::Router,
    user_id: &str,
    key: Option<&str>,
    body: &str,
) -> (StatusCode, String) {
    let mut request = Request::builder()
        .method("POST")
        .uri(format!(
            "/internal/computers/agents/{}/wake",
            user_id.replace('|', "%7C")
        ))
        .header("content-type", "application/json");
    if let Some(key) = key {
        request = request.header("x-internal-auth-key", key);
    }
    let response = app
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn the_route_wakes_for_internal_callers_only() {
    let waker = FakeWaker::answering(vec![Ok(AgentWake::Woken)]);
    let (status, body) = call(
        app(Arc::clone(&waker)),
        ADA,
        Some("test-internal-key"),
        r#"{"cause":"mail_received"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body, r#"{"outcome":"woken"}"#);

    let (status, _) = call(
        app(Arc::clone(&waker)),
        ADA,
        Some("wrong"),
        r#"{"cause":"mention"}"#,
    )
    .await;
    assert!(
        status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN,
        "{status}"
    );
    let (status, _) = call(app(Arc::clone(&waker)), ADA, None, r#"{"cause":"mention"}"#).await;
    assert!(
        status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN,
        "{status}"
    );
    // Refused before the user id is parsed or the method matched.
    let (status, _) = call(app(Arc::clone(&waker)), "not-a-user", None, "").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for (key, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some("test-internal-key"), StatusCode::METHOD_NOT_ALLOWED),
    ] {
        let mut request = Request::builder().method("GET").uri(format!(
            "/internal/computers/agents/{}/wake",
            ADA.replace('|', "%7C")
        ));
        if let Some(key) = key {
            request = request.header("x-internal-auth-key", key);
        }
        let response = app(Arc::clone(&waker))
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{key:?}");
    }
    assert_eq!(waker.calls(), 1);
}

#[tokio::test]
async fn the_route_answers_each_outcome_and_refuses_bad_requests() {
    for (outcome, json) in [
        (AgentWake::Awake, "awake"),
        (AgentWake::Waiting, "waiting"),
        (AgentWake::NotAComputer, "not_a_computer"),
    ] {
        let (status, body) = call(
            app(FakeWaker::answering(vec![Ok(outcome)])),
            ADA,
            Some("test-internal-key"),
            r#"{"cause":"channel_message"}"#,
        )
        .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(body, format!(r#"{{"outcome":"{json}"}}"#));
    }
    let waker = FakeWaker::answering(Vec::new());
    let (status, _) = call(
        app(Arc::clone(&waker)),
        "not-a-user",
        Some("test-internal-key"),
        r#"{"cause":"mention"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        app(Arc::clone(&waker)),
        ADA,
        Some("test-internal-key"),
        r#"{"cause":"nap"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(waker.calls(), 0);
    let (status, _) = call(
        app(FakeWaker::answering(vec![Err(ComputerError::Internal(
            rootcause::report!("down"),
        ))])),
        ADA,
        Some("test-internal-key"),
        r#"{"cause":"mention"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}

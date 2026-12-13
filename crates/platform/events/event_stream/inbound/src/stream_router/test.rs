use super::*;
use event_stream_core::models::ControlEvent;
use event_stream_core::models::NormalizedEvent;

#[test]
fn stream_errors_map_to_their_statuses() {
    for (error, status) in [
        (
            StreamError::BadRequest("bad".to_owned()),
            StatusCode::BAD_REQUEST,
        ),
        (StreamError::Forbidden, StatusCode::FORBIDDEN),
        (StreamError::TooManyStreams, StatusCode::TOO_MANY_REQUESTS),
    ] {
        assert_eq!(StreamHandlerError(error).into_response().status(), status);
    }
}

#[test]
fn the_api_key_digest_is_stable_and_never_the_key() {
    let mut headers = HeaderMap::new();
    headers.insert(USER_API_KEY_HEADER, "mak_secret".parse().unwrap());

    let digest = api_key_digest(&headers);

    assert_eq!(digest, api_key_digest(&headers));
    assert_eq!(digest.len(), 24);
    assert!(!digest.contains("secret"));
}

#[test]
fn events_and_control_events_encode() {
    let event = NormalizedEvent {
        event_id: "e".to_owned(),
        schema_version: 1,
        event_name: "document.updated".to_owned(),
        entity_type: "document".to_owned(),
        entity_id: "d".to_owned(),
        ordering_key: "d".to_owned(),
        occurred_at: chrono::Utc::now(),
        broker_envelope: serde_json::json!({"event_type": "document.updated"}),
    };

    assert!(
        sse_event(StreamItem::Event {
            event: Arc::new(event),
            traceparent: None,
        })
        .is_some()
    );
    assert!(
        sse_event(StreamItem::Control(ControlEvent::Lagged {
            last_event_id: Some("e".to_owned())
        }))
        .is_some()
    );
}

/// The SSE text axum writes for one item.
async fn wire(item: StreamItem) -> String {
    use axum::body::to_bytes;
    let event = sse_event(item).expect("encodes");
    let response = Sse::new(futures::stream::iter([Ok::<_, Infallible>(event)])).into_response();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(body.to_vec()).unwrap()
}

fn document_event() -> NormalizedEvent {
    NormalizedEvent {
        event_id: "0193b3a0-0000-7000-8000-000000000001".to_owned(),
        schema_version: 1,
        event_name: "document.updated".to_owned(),
        entity_type: "document".to_owned(),
        entity_id: "d".to_owned(),
        ordering_key: "d".to_owned(),
        occurred_at: chrono::Utc::now(),
        broker_envelope: serde_json::json!({"event_type": "document.updated", "metadata": {}}),
    }
}

/// A heartbeat has no id, so it never moves a client's `Last-Event-ID`, and
/// `{}` data, since SDK listeners JSON-parse every data line.
#[tokio::test]
async fn a_heartbeat_is_an_idless_event_with_empty_object_data() {
    assert_eq!(
        wire(StreamItem::Heartbeat).await,
        "event: heartbeat\ndata: {}\n\n"
    );
}

/// An agent teammate's delivery adds a top-level `traceparent` beside the
/// envelope; any other delivery is the envelope alone.
#[tokio::test]
async fn a_traceparent_is_a_top_level_key_beside_the_envelope() {
    let traceparent = "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01";
    let traced = wire(StreamItem::Event {
        event: Arc::new(document_event()),
        traceparent: Some(traceparent.to_owned()),
    })
    .await;
    let data: serde_json::Value = serde_json::from_str(
        traced
            .lines()
            .find_map(|line| line.strip_prefix("data: "))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        data,
        serde_json::json!({
            "event_type": "document.updated",
            "metadata": {},
            "traceparent": traceparent,
        })
    );

    let plain = wire(StreamItem::Event {
        event: Arc::new(document_event()),
        traceparent: None,
    })
    .await;
    assert!(
        plain.contains(r#"data: {"event_type":"document.updated","metadata":{}}"#),
        "{plain}"
    );
}

#[test]
fn resume_true_with_a_last_event_id_asks_any_stream_to_replay() {
    let mut headers = HeaderMap::new();
    headers.insert(
        LAST_EVENT_ID_HEADER,
        " 0193b3a0-0000-7000-8000-000000000001 ".parse().unwrap(),
    );
    let yes = ResumeQuery {
        resume: Some("true".to_owned()),
    };
    let other = ResumeQuery {
        resume: Some("1".to_owned()),
    };
    let none = ResumeQuery { resume: None };

    assert_eq!(
        requested_resume(&headers, &yes).as_deref(),
        Some("0193b3a0-0000-7000-8000-000000000001")
    );
    // Without `resume=true` a `Last-Event-ID` (a browser `EventSource`
    // reconnecting) is ignored: the stream opens live.
    for query in [&other, &none] {
        assert_eq!(requested_resume(&headers, query), None);
    }
    assert_eq!(requested_resume(&HeaderMap::new(), &yes), None);
}

/// The router end to end over a fake stream service: which principal each
/// credential becomes, and that a harness token streams.
mod principals {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use futures::stream::BoxStream;
    use macro_authorization_core::models::AccountManagerCredential;
    use macro_authorization_core::models::AuthorizedUserApiKey;
    use macro_authorization_core::models::BotActingUserClaims;
    use macro_authorization_core::models::BotAuthentication;
    use macro_authorization_core::models::BotScope;
    use macro_authorization_core::models::HarnessAuthentication;
    use macro_authorization_core::models::HarnessAuthorizationOwner;
    use macro_authorization_core::models::InternalIdentityClaims;
    use macro_authorization_core::models::MacroAuthorizationError;
    use macro_authorization_core::models::MacroUserAuthentication;
    use macro_authorization_core::models::ValidatedCredential;
    use macro_authorization_inbound::BOT_FOR_MACRO_USER_ID_HEADER;
    use macro_authorization_inbound::BOT_SCOPE_HEADER;
    use macro_authorization_inbound::BOT_TOKEN_HEADER;
    use macro_authorization_inbound::HARNESS_TOKEN_HEADER;
    use macro_authorization_inbound::INTERNAL_API_KEY_HEADER;
    use macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER;
    use macro_user_id::cowlike::CowLike as _;
    use model_user::UserContext;
    use rootcause::Report;
    use std::sync::Mutex;
    use tower::ServiceExt as _;

    const USER: &str = "macro|listener@example.com";
    const OWNED_BOT: Uuid = Uuid::from_u128(0xb01);
    const BORROWED_BOT: Uuid = Uuid::from_u128(0xb02);
    const HARNESS: Uuid = Uuid::from_u128(0x4a);
    const GRANT: Uuid = Uuid::from_u128(0x6a);

    fn context() -> UserContext {
        UserContext {
            user_id: USER.to_owned(),
            fusion_user_id: "fusion".to_owned(),
            permissions: None,
            organization_id: None,
        }
    }

    fn acting(origin: CredentialOrigin) -> MacroUserAuthentication {
        MacroUserAuthentication {
            origin,
            agent_id: None,
            agent_via: None,
            routine_id: None,
            artifact_id: None,
            macro_user_id: macro_user_id::user_id::MacroUserIdStr::parse_from_str(USER)
                .unwrap()
                .into_owned(),
            user_context: context(),
        }
    }

    /// Admits `session` (bearer), `mak_own` and `mak_managed` API keys, bot
    /// tokens naming a bot id, `harness`, and the internal key `internal`.
    #[derive(Clone)]
    struct Auth;

    impl MacroAuthorizationService for Auth {
        async fn authorize(
            &self,
            jwt: &str,
        ) -> Result<UserContext, Report<MacroAuthorizationError>> {
            if jwt == "session" {
                Ok(context())
            } else {
                Err(Report::new(MacroAuthorizationError::InvalidCredentials))
            }
        }

        async fn authorize_identity(
            &self,
            jwt: &str,
        ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
            self.authorize(jwt).await.map(ValidatedCredential::session)
        }

        async fn authorize_user_api_key(
            &self,
            api_key: &str,
        ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
            let account_manager = match api_key {
                "mak_own" => None,
                "mak_managed" => Some(AccountManagerCredential {
                    grant_id: GRANT,
                    manager_user_id: macro_user_id::user_id::MacroUserIdStr::parse_from_str(
                        "macro|manager@example.com",
                    )
                    .unwrap()
                    .into_owned(),
                    via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                    scopes: macro_authorization_core::models::ScopeSet::ALL,
                }),
                _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
            };
            Ok(AuthorizedUserApiKey {
                user_context: context(),
                account_manager,
            })
        }

        async fn authorize_bot(
            &self,
            bot_token: &str,
            bot_scope: BotScope,
            _acting_user: Option<BotActingUserClaims>,
        ) -> Result<BotAuthentication, Report<MacroAuthorizationError>> {
            let bot_id = Uuid::parse_str(bot_token)
                .map_err(|_| Report::new(MacroAuthorizationError::InvalidCredentials))?;
            Ok(BotAuthentication {
                bot_id: bot_id::BotId::new_from_uuid(bot_id),
                token_id: Uuid::from_u128(0x70),
                bot_scope,
                team_id: None,
                acting_user: Some(acting(CredentialOrigin::Bot)),
            })
        }

        async fn authorize_harness(
            &self,
            harness_token: &str,
            _acting_user_claim: Option<String>,
        ) -> Result<HarnessAuthentication, Report<MacroAuthorizationError>> {
            if harness_token != "harness" {
                return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
            }
            Ok(HarnessAuthentication {
                harness_id: harness_id::HarnessId::new_from_uuid(HARNESS),
                token_id: Uuid::from_u128(0x71),
                owner: HarnessAuthorizationOwner::User {
                    user_id: USER.to_owned(),
                },
                acting_user: acting(CredentialOrigin::Harness),
            })
        }

        async fn authorize_internal(
            &self,
            provided_key: &str,
            _claims: InternalIdentityClaims,
        ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
            if provided_key == "internal" {
                Ok(Some(context()))
            } else {
                Err(Report::new(MacroAuthorizationError::InvalidCredentials))
            }
        }
    }

    /// Records who opened a stream and hands back one `agent_trigger.new`.
    #[derive(Clone, Default)]
    struct Streams {
        opened: Arc<Mutex<Vec<StreamPrincipal>>>,
    }

    /// Streams that never send anything, as a quiet stream does.
    #[derive(Clone, Default)]
    struct QuietStreams;

    impl EventStreamService for QuietStreams {
        async fn open_stream(
            &self,
            _request: OpenStream,
        ) -> Result<BoxStream<'static, StreamItem>, StreamError> {
            Ok(Box::pin(futures::stream::pending()))
        }
    }

    /// A quiet stream's first bytes are the `: open` comment, written at
    /// once, so a gateway that forwards headers only with body bytes sends
    /// them now; and every response advertises the heartbeat interval.
    #[tokio::test(start_paused = true)]
    async fn a_quiet_stream_opens_with_a_comment_and_advertises_heartbeats() {
        use http_body_util::BodyExt as _;

        let router: Router = event_stream_router(EventStreamRouterState::new(
            QuietStreams,
            Owners,
            MacroAuthorizationState::new(Arc::new(Auth)),
        ));
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/webhook/events/stream?scope=user&filters=%5B%7B%22events%22%3A%5B%22agent_trigger.new%22%5D%7D%5D")
                    .header("authorization", "Bearer session")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(STREAM_HEARTBEAT_HEADER).unwrap(),
            "20"
        );
        let mut body = response.into_body();
        let first = tokio::time::timeout(Duration::from_millis(10), body.frame())
            .await
            .expect("the comment is written before any keep-alive")
            .unwrap()
            .unwrap()
            .into_data()
            .unwrap();
        assert_eq!(&first[..], b": open\n\n");
    }

    impl EventStreamService for Streams {
        async fn open_stream(
            &self,
            request: OpenStream,
        ) -> Result<BoxStream<'static, StreamItem>, StreamError> {
            self.opened.lock().unwrap().push(request.principal);
            let event = NormalizedEvent {
                event_id: "0193b3a0-0000-7000-8000-000000000001".to_owned(),
                schema_version: 1,
                event_name: "agent_trigger.new".to_owned(),
                entity_type: "bot".to_owned(),
                entity_id: OWNED_BOT.to_string(),
                ordering_key: OWNED_BOT.to_string(),
                occurred_at: chrono::Utc::now(),
                broker_envelope: serde_json::json!({ "event_type": "agent_trigger.new" }),
            };
            Ok(Box::pin(futures::stream::iter([StreamItem::Event {
                event: Arc::new(event),
                traceparent: None,
            }])))
        }
    }

    #[derive(Clone)]
    struct Owners;

    impl BotOwners for Owners {
        async fn is_owned_by(
            &self,
            bot_id: Uuid,
            user_id: &str,
        ) -> Result<bool, rootcause::Report> {
            Ok(bot_id == OWNED_BOT && user_id == USER)
        }
    }

    /// Open a stream with `headers`; the status, the body and who it opened as.
    async fn open(headers: &[(&str, &str)]) -> (StatusCode, String, Option<StreamPrincipal>) {
        let streams = Streams::default();
        let router: Router = event_stream_router(EventStreamRouterState::new(
            streams.clone(),
            Owners,
            MacroAuthorizationState::new(Arc::new(Auth)),
        ));
        let mut request = Request::builder().uri(
            "/webhook/events/stream?scope=user&filters=%5B%7B%22events%22%3A%5B%22agent_trigger.new%22%5D%7D%5D",
        );
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = router
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let opened = streams.opened.lock().unwrap().first().cloned();
        (status, String::from_utf8_lossy(&body).into_owned(), opened)
    }

    #[tokio::test]
    async fn a_harness_token_streams_agent_triggers_as_its_acting_user() {
        let (status, body, opened) = open(&[(HARNESS_TOKEN_HEADER, "harness")]).await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("event: agent_trigger.new"), "{body}");
        let principal = opened.unwrap();
        assert_eq!(
            principal.kind,
            PrincipalKind::Harness {
                harness_id: HARNESS,
                user: macro_user_id::user_id::MacroUserIdStr::parse_from_str(USER)
                    .unwrap()
                    .into_owned(),
            }
        );
    }

    #[tokio::test]
    async fn each_credential_becomes_its_principal() {
        let session = open(&[("authorization", "Bearer session")])
            .await
            .2
            .unwrap();
        assert!(matches!(
            session.kind,
            PrincipalKind::User { api_key: false, .. }
        ));

        let api_key = open(&[(USER_API_KEY_HEADER, "mak_own")]).await.2.unwrap();
        assert!(matches!(
            api_key.kind,
            PrincipalKind::User { api_key: true, .. }
        ));
        assert!(api_key.credential_id.starts_with("api_key:"));
        assert!(!api_key.credential_id.contains("mak_own"));

        // No account manager scope reaches the event stream.
        let (managed_status, _, managed) = open(&[(USER_API_KEY_HEADER, "mak_managed")]).await;
        assert_eq!(managed_status, StatusCode::FORBIDDEN);
        assert!(managed.is_none());

        let owned_bot = OWNED_BOT.to_string();
        let owned = open(&[
            (BOT_TOKEN_HEADER, owned_bot.as_str()),
            (BOT_SCOPE_HEADER, "user"),
            (BOT_FOR_MACRO_USER_ID_HEADER, USER),
        ])
        .await
        .2
        .unwrap();
        assert!(matches!(
            owned.kind,
            PrincipalKind::Bot {
                owned_by_user: true,
                ..
            }
        ));

        let borrowed_bot = BORROWED_BOT.to_string();
        let borrowed = open(&[
            (BOT_TOKEN_HEADER, borrowed_bot.as_str()),
            (BOT_SCOPE_HEADER, "user"),
            (BOT_FOR_MACRO_USER_ID_HEADER, USER),
        ])
        .await
        .2
        .unwrap();
        assert!(matches!(
            borrowed.kind,
            PrincipalKind::Bot {
                owned_by_user: false,
                ..
            }
        ));
    }

    #[tokio::test]
    async fn an_internal_credential_is_refused_and_no_credential_is_unauthorized() {
        let (internal, _, opened) = open(&[
            (INTERNAL_API_KEY_HEADER, "internal"),
            (INTERNAL_MACRO_USER_ID_HEADER, USER),
        ])
        .await;
        assert_eq!(internal, StatusCode::FORBIDDEN);
        assert!(opened.is_none());

        let (anonymous, _, _) = open(&[]).await;
        assert_eq!(anonymous, StatusCode::UNAUTHORIZED);
    }

    /// A `POST` selects the stream from its body, so filter ids stay out of
    /// the URL, and is the one route an internal credential may hold, as its
    /// acting user.
    #[tokio::test]
    async fn a_post_body_selects_the_stream_and_admits_an_internal_caller() {
        let streams = Streams::default();
        let router: Router = event_stream_router(EventStreamRouterState::new(
            streams.clone(),
            Owners,
            MacroAuthorizationState::new(Arc::new(Auth)),
        ));
        let request = Request::builder()
            .method("POST")
            .uri("/events/stream")
            .header(INTERNAL_API_KEY_HEADER, "internal")
            .header(INTERNAL_MACRO_USER_ID_HEADER, USER)
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::json!({"scope": "user", "filters": [{"events": ["agent_trigger.new"]}]})
                    .to_string(),
            ))
            .unwrap();

        let response = router.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let principal = streams.opened.lock().unwrap().first().cloned().unwrap();
        assert_eq!(
            principal.kind,
            PrincipalKind::User {
                user: macro_user_id::user_id::MacroUserIdStr::parse_from_str(USER)
                    .unwrap()
                    .into_owned(),
                api_key: false,
            }
        );
        assert_eq!(principal.credential_id, "internal");
    }

    /// An internal caller must name, in the standard header, the user it
    /// authenticated as: a service's configured default identity never opens
    /// a stream.
    #[tokio::test]
    async fn a_post_from_an_internal_caller_not_naming_its_user_is_refused() {
        for named in [None, Some("macro|someone-else@example.com")] {
            let streams = Streams::default();
            let router: Router = event_stream_router(EventStreamRouterState::new(
                streams.clone(),
                Owners,
                MacroAuthorizationState::new(Arc::new(Auth)),
            ));
            let mut request = Request::builder()
                .method("POST")
                .uri("/events/stream")
                .header(INTERNAL_API_KEY_HEADER, "internal")
                .header("content-type", "application/json");
            if let Some(named) = named {
                request = request.header(INTERNAL_MACRO_USER_ID_HEADER, named);
            }
            let request = request
                .body(Body::from(
                    serde_json::json!({"scope": "user", "filters": [{"events": ["agent_trigger.new"]}]})
                        .to_string(),
                ))
                .unwrap();

            let response = router.oneshot(request).await.unwrap();

            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{named:?}");
            assert!(streams.opened.lock().unwrap().is_empty());
        }
    }

    /// The manager key `mak_managed` until its grant is revoked, after which
    /// it no longer authenticates, as `find_key_owner` reads only active
    /// grants.
    #[derive(Clone, Default)]
    struct RevocableAuth {
        revoked: Arc<std::sync::atomic::AtomicBool>,
    }

    impl MacroAuthorizationService for RevocableAuth {
        async fn authorize(
            &self,
            _jwt: &str,
        ) -> Result<UserContext, Report<MacroAuthorizationError>> {
            Err(Report::new(MacroAuthorizationError::InvalidCredentials))
        }

        async fn authorize_identity(
            &self,
            jwt: &str,
        ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
            self.authorize(jwt).await.map(ValidatedCredential::session)
        }

        async fn authorize_user_api_key(
            &self,
            api_key: &str,
        ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
            if api_key != "mak_managed" || self.revoked.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
            }
            Auth.authorize_user_api_key(api_key).await
        }

        async fn authorize_internal(
            &self,
            _provided_key: &str,
            _claims: InternalIdentityClaims,
        ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
            Err(Report::new(MacroAuthorizationError::InvalidCredentials))
        }
    }

    /// Keeps each opened stream's credential check.
    #[derive(Clone, Default)]
    struct CheckedStreams {
        credentials: Arc<Mutex<Vec<Arc<dyn CredentialCheck>>>>,
    }

    impl EventStreamService for CheckedStreams {
        async fn open_stream(
            &self,
            request: OpenStream,
        ) -> Result<BoxStream<'static, StreamItem>, StreamError> {
            self.credentials.lock().unwrap().push(request.credential);
            Ok(Box::pin(futures::stream::pending()))
        }
    }

    /// `/events/stream` is outside every scope a manager's grant can hold,
    /// so a manager's key can't open a stream at all, and nothing outlives
    /// its revocation.
    #[tokio::test]
    async fn a_manager_cannot_open_a_stream() {
        let auth = RevocableAuth::default();
        let streams = CheckedStreams::default();
        let router: Router = event_stream_router(EventStreamRouterState::new(
            streams.clone(),
            Owners,
            MacroAuthorizationState::new(Arc::new(auth.clone())),
        ));
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/events/stream?scope=user&filters=%5B%7B%22events%22%3A%5B%22agent_trigger.new%22%5D%7D%5D")
                    .header(USER_API_KEY_HEADER, "mak_managed")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(streams.credentials.lock().unwrap().is_empty());
    }
}

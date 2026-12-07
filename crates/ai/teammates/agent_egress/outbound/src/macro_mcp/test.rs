use super::*;
use agent_egress_core::model::{AgentSessionId, McpServerSlug};
use connectors_core::models::Selection;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").expect("a valid user id")
}

fn connected(slug: &str) -> McpDestination {
    McpDestination::Connected(McpServerSlug::parse(slug).expect("a valid slug"))
}

/// A syntactically valid JWT whose payload carries `exp`, and nothing else
/// real - `token_expiry` reads without verifying.
fn jwt_expiring_at(exp: i64) -> String {
    use base64::Engine;
    let encode = |bytes: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    format!(
        "{}.{}.{}",
        encode(br#"{"alg":"RS256","kid":"macro"}"#),
        encode(format!(r#"{{"exp":{exp}}}"#).as_bytes()),
        encode(b"unverified"),
    )
}

/// Counts mints, records the agent each was for, and answers with a
/// fixed-expiry token.
struct CountingTokens {
    minted: AtomicUsize,
    agents: Mutex<Vec<BotId>>,
    expires_at: DateTime<Utc>,
}

impl CountingTokens {
    fn expiring_at(expires_at: DateTime<Utc>) -> Self {
        Self {
            minted: AtomicUsize::new(0),
            agents: Mutex::new(Vec::new()),
            expires_at,
        }
    }

    fn fresh() -> Self {
        Self::expiring_at(Utc::now() + ChronoDuration::hours(1))
    }
}

impl MacroApiTokens for &CountingTokens {
    async fn mint(
        &self,
        _owner: &MacroUserIdStr<'static>,
        agent: BotId,
        _session: uuid::Uuid,
    ) -> Result<String, EgressError> {
        self.agents.lock().expect("lock").push(agent);
        let count = self.minted.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(format!(
            "{}#{count}",
            jwt_expiring_at(self.expires_at.timestamp())
        ))
    }
}

/// Records what reached it; the tests only care that delegation happened.
#[derive(Default)]
struct SpyInner {
    asked: Mutex<Vec<String>>,
}

impl McpCredentials for &SpyInner {
    async fn resolve(
        &self,
        _owner: &MacroUserIdStr<'static>,
        _caller: McpCaller,
        _selection: &Selection,
        destination: &McpDestination,
    ) -> Result<McpResolution, EgressError> {
        let McpDestination::Connected(slug) = destination else {
            unreachable!("the decorator answers Macro's own destination itself");
        };
        self.asked.lock().expect("lock").push(slug.to_string());
        Err(EgressError::UnknownServer(slug.clone()))
    }
}

fn macro_url() -> Url {
    Url::parse("https://mcp.macro.com/mcp").expect("url")
}

#[tokio::test]
async fn answers_macros_own_destination_with_a_minted_token() {
    let tokens = CountingTokens::fresh();
    let inner = SpyInner::default();
    let credentials = WithMacroMcp::new(&inner, &tokens, macro_url(), false).expect("constructed");

    let McpResolution::Connected(call) = credentials
        .resolve(
            &owner(),
            McpCaller::Session {
                agent: BotId::TEST_A,
                session: AgentSessionId::new_from_uuid(uuid::Uuid::nil()),
            },
            &Selection::All,
            &McpDestination::Macro,
        )
        .await
        .expect("resolved")
    else {
        panic!("Macro's own server is always connected");
    };

    assert_eq!(call.url().as_str(), "https://mcp.macro.com/mcp");
    assert!(
        inner.asked.lock().expect("lock").is_empty(),
        "Macro's own destination must never consult the owner's rows"
    );
}

/// The token is the owner's identity for its whole lifetime; re-minting per
/// request would spend an exchange round trip on every tool call.
#[tokio::test]
async fn reuses_a_token_until_it_nears_expiry() {
    let tokens = CountingTokens::fresh();
    let inner = SpyInner::default();
    let credentials = WithMacroMcp::new(&inner, &tokens, macro_url(), false).expect("constructed");

    for _ in 0..3 {
        credentials
            .resolve(
                &owner(),
                McpCaller::Session {
                    agent: BotId::TEST_A,
                    session: AgentSessionId::new_from_uuid(uuid::Uuid::nil()),
                },
                &Selection::All,
                &McpDestination::Macro,
            )
            .await
            .expect("resolved");
    }

    assert_eq!(tokens.minted.load(Ordering::SeqCst), 1);
}

/// The token carries the session's agent, so one owner's two agents must
/// each get their own: a hit for one would post the other's comments under
/// the wrong name.
#[tokio::test]
async fn each_agent_of_one_owner_gets_its_own_token() {
    let tokens = CountingTokens::fresh();
    let inner = SpyInner::default();
    let credentials = WithMacroMcp::new(&inner, &tokens, macro_url(), false).expect("constructed");

    for agent in [BotId::TEST_A, BotId::TEST_B, BotId::TEST_A] {
        credentials
            .resolve(
                &owner(),
                McpCaller::Session {
                    agent: agent,
                    session: AgentSessionId::new_from_uuid(uuid::Uuid::nil()),
                },
                &Selection::All,
                &McpDestination::Macro,
            )
            .await
            .expect("resolved");
    }

    assert_eq!(
        *tokens.agents.lock().expect("lock"),
        [BotId::TEST_A, BotId::TEST_B]
    );
}

#[tokio::test]
async fn a_token_about_to_expire_is_replaced() {
    // Inside the margin from the start, so every resolve re-mints.
    let tokens = CountingTokens::expiring_at(Utc::now() + ChronoDuration::minutes(1));
    let inner = SpyInner::default();
    let credentials = WithMacroMcp::new(&inner, &tokens, macro_url(), false).expect("constructed");

    for _ in 0..2 {
        credentials
            .resolve(
                &owner(),
                McpCaller::Session {
                    agent: BotId::TEST_A,
                    session: AgentSessionId::new_from_uuid(uuid::Uuid::nil()),
                },
                &Selection::All,
                &McpDestination::Macro,
            )
            .await
            .expect("resolved");
    }

    assert_eq!(tokens.minted.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn every_other_slug_delegates_to_the_inner_resolver() {
    let tokens = CountingTokens::fresh();
    let inner = SpyInner::default();
    let credentials = WithMacroMcp::new(&inner, &tokens, macro_url(), false).expect("constructed");

    let refusal = credentials
        .resolve(
            &owner(),
            McpCaller::Session {
                agent: BotId::TEST_A,
                session: AgentSessionId::new_from_uuid(uuid::Uuid::nil()),
            },
            &Selection::All,
            &connected("linear"),
        )
        .await
        .expect_err("the spy refuses everything");

    assert!(matches!(refusal, EgressError::UnknownServer(_)));
    assert_eq!(*inner.asked.lock().expect("lock"), ["linear"]);
    assert_eq!(tokens.minted.load(Ordering::SeqCst), 0);
}

/// A deployed environment pointing Macro's own MCP server at cleartext is
/// misconfigured; it must fail at boot, not at the first tool call.
#[tokio::test]
async fn refuses_a_cleartext_url_unless_local_dev_permits_it() {
    let tokens = CountingTokens::fresh();
    let url = Url::parse("http://mcp-service:8080/mcp").expect("url");

    let refusal = WithMacroMcp::new(&SpyInner::default(), &tokens, url.clone(), false)
        .err()
        .expect("refused");
    assert!(matches!(refusal, EgressError::InsecureUpstream(_)));

    let inner = SpyInner::default();
    let permitted = WithMacroMcp::new(&inner, &tokens, url, true).expect("constructed");
    let McpResolution::Connected(call) = permitted
        .resolve(
            &owner(),
            McpCaller::Session {
                agent: BotId::TEST_A,
                session: AgentSessionId::new_from_uuid(uuid::Uuid::nil()),
            },
            &Selection::All,
            &McpDestination::Macro,
        )
        .await
        .expect("resolved")
    else {
        panic!("Macro's own server is always connected");
    };
    assert_eq!(call.url().as_str(), "http://mcp-service:8080/mcp");
}

#[test]
fn reads_the_expiry_off_a_minted_token() {
    let expires = Utc::now().timestamp() + 900;
    let expiry = token_expiry(&jwt_expiring_at(expires)).expect("readable");
    assert_eq!(expiry.timestamp(), expires);
}

#[test]
fn an_unreadable_token_is_an_upstream_error() {
    for garbage in ["", "not-a-jwt", "a.b.c", "a.!!!.c"] {
        let refusal = token_expiry(garbage).expect_err(garbage);
        assert!(matches!(refusal, EgressError::Upstream(_)), "{garbage}");
    }
}

#[tokio::test]
async fn sessions_of_the_same_agent_never_share_mcp_credentials() {
    let tokens = CountingTokens::fresh();
    let inner = SpyInner::default();
    let credentials = WithMacroMcp::new(&inner, &tokens, macro_url(), false).unwrap();
    let first = uuid::Uuid::now_v7();
    let second = uuid::Uuid::now_v7();
    for session in [first, second, first] {
        credentials
            .resolve(
                &owner(),
                McpCaller::Session {
                    agent: BotId::TEST_A,
                    session: AgentSessionId::new_from_uuid(session),
                },
                &Selection::All,
                &McpDestination::Macro,
            )
            .await
            .unwrap();
    }
    assert_eq!(tokens.minted.load(Ordering::SeqCst), 2);
}

/// A routine run's token signs its routine and, for a dry run, its scope.
#[test]
fn a_routine_token_signs_its_routine_and_scope() {
    let routine = macro_uuid::Uuid::from_u128(7);
    assert_eq!(
        SignedClaims::routine(
            None,
            routine,
            None,
            None,
            Some(agent_attribution::scope::SessionScope::DryRun)
        ),
        SignedClaims {
            agent_id: None,
            agent_via: None,
            agent_session_id: None,
            agent_correlation_id: None,
            agent_scope: Some(agent_attribution::scope::SessionScope::DryRun),
            routine_id: Some(routine),
            routine_run: None,
            routine_cascade: None,
        }
    );
}

/// A real run's token signs the run, so the AI its code spends is the run's.
#[test]
fn a_routine_run_token_signs_its_run() {
    use base64::Engine;

    let routine = macro_uuid::Uuid::from_u128(7);
    let run = RoutineRun {
        routine_id: routine,
        run_id: macro_uuid::Uuid::from_u128(8),
        root_id: macro_uuid::Uuid::from_u128(9),
        step: Some(2),
    };
    let cascade = agent_attribution::Cascade::root(macro_uuid::Uuid::from_u128(10), routine);
    let token = encode_macro_api_token(
        SignedClaims::routine(None, routine, Some(run), Some(cascade), None).token_args(
            "fusion".into(),
            "macro|owner@example.com".into(),
            None,
            "fixture".into(),
            include_str!(
                "../../../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
            )
            .into(),
            60,
        ),
    )
    .unwrap();
    let payload = token.split('.').nth(1).unwrap();
    let claims: serde_json::Value = serde_json::from_slice(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(payload)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(claims["routine_id"], routine.to_string());
    assert_eq!(claims["routine_run_id"], run.run_id.to_string());
    assert_eq!(claims["routine_root_id"], run.root_id.to_string());
    assert_eq!(claims["routine_step"], 2);
    assert_eq!(
        claims["routine_cascade"],
        serde_json::json!({
            "id": cascade.id,
            "run_id": cascade.run_id,
            "path": [routine],
        })
    );
}

#[tokio::test]
async fn an_account_never_reaches_macros_own_server() {
    let tokens = CountingTokens::fresh();
    let inner = SpyInner::default();
    let credentials = WithMacroMcp::new(&inner, &tokens, macro_url(), false).unwrap();

    let refused = credentials
        .resolve(
            &owner(),
            McpCaller::Account,
            &Selection::All,
            &McpDestination::Macro,
        )
        .await;

    assert!(matches!(refused, Err(EgressError::Unroutable(_))));
    assert_eq!(tokens.minted.load(Ordering::SeqCst), 0);
}

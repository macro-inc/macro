use std::time::{Duration, Instant};

use uuid::Uuid;

use super::{RUN_IDLE, Totals};

#[test]
fn each_report_yields_only_the_bytes_beyond_the_largest_total_before_it() {
    let totals = Totals {
        runs: Default::default(),
    };
    let now = Instant::now();
    let run = Uuid::from_u128(1);
    assert_eq!(totals.advance("a", run, 100, now), 100);
    assert_eq!(totals.advance("a", run, 100, now), 0);
    assert_eq!(totals.advance("a", run, 40, now), 0);
    assert_eq!(totals.advance("a", run, 250, now), 150);
    // Another run, and another agent's run with the same id, start at zero.
    assert_eq!(totals.advance("a", Uuid::from_u128(2), 30, now), 30);
    assert_eq!(totals.advance("b", run, 30, now), 30);
}

#[test]
fn a_run_idle_for_an_hour_is_forgotten() {
    let totals = Totals {
        runs: Default::default(),
    };
    let start = Instant::now();
    let run = Uuid::from_u128(1);
    assert_eq!(totals.advance("a", run, 100, start), 100);
    let later = start + RUN_IDLE + Duration::from_secs(1);
    assert_eq!(totals.advance("b", Uuid::from_u128(9), 1, later), 1);
    assert_eq!(totals.runs.lock().unwrap().len(), 1);
}

mod handler {
    use std::sync::Arc;

    use ai_billing_core::DisabledAiAdmissionService;
    use axum::{Router, body::Body, http::Request};
    use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
    use tower::ServiceExt;
    use uuid::Uuid;
    use {
        feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
        feature_flags_core::fake::FakeFeatureFlags,
    };
    use {
        feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
        feature_flags_outbound::fake::FakeFeatureFlags,
    };

    use super::super::{ProxyGateway, router};
    use crate::anthropic_gateway::brain::{
        BrainAccess, BrainAuthenticator, BrainCaller, BrainLookup, BrainRollout,
    };
    use crate::solver_runs::test::AGENT;
    use axum::http::StatusCode;

    const CREATOR: &str = "macro|admin@macro.com";
    const TEAM: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);
    const SESSION: &str = "0193a1b2-0000-4000-8000-000000000001";

    struct OneAgent;

    impl BrainAuthenticator for OneAgent {
        fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a> {
            Box::pin(async move {
                Ok((key == "mak_agent").then(|| BrainCaller {
                    user_id: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
                    team_id: TEAM,
                    payer: MacroUserIdStr::parse_from_str(CREATOR)
                        .unwrap()
                        .into_owned(),
                }))
            })
        }
    }

    fn app() -> Router {
        let creator = MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned();
        let mut creators = agent_credentials::FakeAgentCreators::default();
        creators.set(
            MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
            creator.clone(),
        );
        let mut flags = FakeFeatureFlags::default();
        flags.set(
            creator,
            Ok(FlagSnapshot::new([(
                agent_credentials::AGENT_TEAMMATES_FLAG.into(),
                FlagValue::Boolean(true),
            )])),
        );
        let access = BrainAccess {
            brains: Arc::new(OneAgent),
            rollout: BrainRollout::new(creators, flags),
            admission: Arc::new(DisabledAiAdmissionService),
            credit_pauses: Arc::new(crate::teammates::RecordedPauses::default()),
        };
        router(ProxyGateway::new(access))
    }

    async fn post(app: &Router, key: &str, body: String) -> StatusCode {
        app.clone()
            .oneshot(
                Request::post("/brain/proxy/usage")
                    .header("authorization", format!("Bearer {key}"))
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    }

    fn report(total: &str) -> String {
        format!(r#"{{"sessionId":"{SESSION}","totalBytes":{total}}}"#)
    }

    #[tokio::test]
    async fn a_report_is_accepted_and_one_with_nothing_new_too() {
        let app = app();
        assert_eq!(
            post(&app, "mak_agent", report("500")).await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            post(&app, "mak_agent", report("500")).await,
            StatusCode::NO_CONTENT
        );
    }

    #[tokio::test]
    async fn a_bad_key_a_bad_body_and_an_oversize_report_are_refused() {
        let app = app();
        assert_eq!(
            post(&app, "mak_nobody", report("1")).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            post(&app, "mak_agent", "{}".into()).await,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            post(&app, "mak_agent", " ".repeat(2000)).await,
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }
}

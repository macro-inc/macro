use std::sync::Mutex;

use axum::body::Body;
use axum::http::{Request, header};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt;
use {entity_access_core::models::AdminTeamRole, entity_access_core::models::EntityAccessReceipt};
use {
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
};

use super::*;
use team_agents_core::browser_network::key::BrowserNetworkKey;
use team_agents_core::browser_network::{
    AgentBrowserNetwork, LeaseRenewed, ProxyFailed, RenewLease,
};
use team_agents_core::browser_proxies::{
    BrowserNetworkEvents, ComputerCaller, EventCursor, ImportedProxy, RoundReport,
};

const INTERNAL_KEY: &str = "internal-key";
const PASSWORD: &str = "hunter2-secret";

/// The pool's operator calls, recorded: what each import was given.
#[derive(Default)]
struct Recording {
    imports: Mutex<Vec<Vec<(ProxyCountry, ProxyScheme, Option<DateTime<Utc>>)>>>,
    drains: Mutex<u32>,
}

impl BrowserProxyService for Recording {
    async fn computer(&self, _: &BrowserNetworkKey) -> Result<ComputerCaller, TeamAgentError> {
        Err(TeamAgentError::Forbidden("no computers here"))
    }
    async fn own_network(&self, _: ComputerCaller) -> Result<AgentBrowserNetwork, TeamAgentError> {
        unreachable!("only the operator routes are tested")
    }
    async fn renew(
        &self,
        _: ComputerCaller,
        _: RenewLease,
    ) -> Result<LeaseRenewed, TeamAgentError> {
        unreachable!("only the operator routes are tested")
    }
    async fn report_failed(&self, _: ComputerCaller, _: ProxyFailed) -> Result<(), TeamAgentError> {
        unreachable!("only the operator routes are tested")
    }
    async fn import(&self, proxies: Vec<ImportedProxy>) -> Result<ImportReport, TeamAgentError> {
        let added = u32::try_from(proxies.len()).unwrap();
        self.imports.lock().unwrap().push(
            proxies
                .into_iter()
                .map(|proxy| (proxy.country, proxy.scheme, proxy.expires_at))
                .collect(),
        );
        Ok(ImportReport {
            added,
            assigned: 1,
            ..ImportReport::default()
        })
    }
    async fn drain(&self) -> Result<u32, TeamAgentError> {
        *self.drains.lock().unwrap() += 1;
        Ok(2)
    }
    async fn round(&self) -> RoundReport {
        unreachable!("only the operator routes are tested")
    }
    async fn counts(&self) -> Result<PoolCounts, TeamAgentError> {
        Ok(PoolCounts {
            usable: 10,
            leased: 3,
            bad: 1,
            lapsed: 0,
            waiting: 2,
            waiting_asking: 1,
        })
    }
    async fn exit_of(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<team_agents_core::browser_network::ProxyUpstream>, TeamAgentError> {
        unreachable!("not a route")
    }

    async fn events(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: Option<EventCursor>,
        _: u16,
    ) -> Result<BrowserNetworkEvents, TeamAgentError> {
        unreachable!("only the operator routes are tested")
    }
}

/// Admits the internal key and one agent's own key, nothing else.
#[derive(Clone, Default)]
struct FakeAuthorization;

impl MacroAuthorizationService for FakeAuthorization {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if jwt == "agent-key" {
            return Ok(UserContext {
                user_id: "macro|agent@agents.example.com".to_owned(),
                fusion_user_id: "fusion-agent".to_owned(),
                organization_id: None,
                permissions: None,
            });
        }
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        let context = self.authorize(jwt).await?;
        let mut credential =
            macro_authorization_core::models::ValidatedCredential::session(context);
        credential.origin = macro_authorization_core::models::CredentialOrigin::MacroApiJwt;
        Ok(credential)
    }

    async fn authorize_internal(
        &self,
        key: &str,
        _: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if key == INTERNAL_KEY {
            return Ok(None);
        }
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

fn router(service: Arc<Recording>) -> Router {
    browser_proxies_router(BrowserProxiesRouterState {
        service,
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    })
}

fn import_request(credential: (&str, &str), body: serde_json::Value) -> Request<Body> {
    Request::post("/internal/browser-proxies/import")
        .header(credential.0, credential.1)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn body_text(response: Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[tokio::test]
async fn an_import_encrypts_nothing_for_anyone_but_an_internal_caller() {
    let service = Arc::new(Recording::default());
    let body = serde_json::json!({
        "country": "US",
        "scheme": "http",
        "lines": [format!("10.0.0.1:12323:user:{PASSWORD}")],
    });

    for credential in [
        (header::AUTHORIZATION.as_str(), "Bearer agent-key"),
        (
            macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
            "wrong-key",
        ),
    ] {
        let response = router(service.clone())
            .oneshot(import_request(credential, body.clone()))
            .await
            .unwrap();
        assert!(response.status().is_client_error(), "{credential:?}");
    }
    let status = router(service.clone())
        .oneshot(
            Request::get("/internal/browser-proxies/status")
                .header(header::AUTHORIZATION, "Bearer agent-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(status.status().is_client_error());
    assert!(service.imports.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_internal_import_lands_every_line_and_answers_counts_only() {
    let service = Arc::new(Recording::default());
    let response = router(service.clone())
        .oneshot(import_request(
            (
                macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
                INTERNAL_KEY,
            ),
            serde_json::json!({
                "country": "US",
                "scheme": "http",
                "expires": "2027-01-31",
                "lines": [
                    "# a provider's comment",
                    format!("10.0.0.1:12323:user:{PASSWORD}"),
                    "",
                    format!("10.0.0.2:12323:user:{PASSWORD}"),
                    format!("10.0.0.1:12323:user:{PASSWORD}"),
                ],
            }),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let text = body_text(response).await;
    assert!(
        !text.contains(PASSWORD) && !text.contains("10.0.0."),
        "{text}"
    );
    let view: ImportView = serde_json::from_str(&text).unwrap();
    assert_eq!(
        view,
        ImportView {
            read: 2,
            added: 2,
            rotated: 0,
            revived: 0,
            unchanged: 0,
            assigned: 1,
        }
    );
    let lapses = "2027-02-01T00:00:00Z".parse::<DateTime<Utc>>().unwrap();
    assert_eq!(
        *service.imports.lock().unwrap(),
        vec![vec![
            (ProxyCountry::US, ProxyScheme::Http, Some(lapses)),
            (ProxyCountry::US, ProxyScheme::Http, Some(lapses)),
        ]]
    );
}

#[tokio::test]
async fn a_malformed_list_is_refused_by_line_number_without_its_text() {
    let service = Arc::new(Recording::default());
    let response = router(service.clone())
        .oneshot(import_request(
            (
                macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
                INTERNAL_KEY,
            ),
            serde_json::json!({
                "country": "US",
                "scheme": "http",
                "lines": [
                    format!("10.0.0.1:12323:user:{PASSWORD}"),
                    format!("10.0.0.2-no-port-{PASSWORD}"),
                ],
            }),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let text = body_text(response).await;
    assert!(text.contains("line 2"), "{text}");
    assert!(!text.contains(PASSWORD), "{text}");
    assert!(service.imports.lock().unwrap().is_empty());
}

#[tokio::test]
async fn status_and_drain_answer_the_pools_counts() {
    let service = Arc::new(Recording::default());
    let internal = |request: axum::http::request::Builder| {
        request
            .header(
                macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
                INTERNAL_KEY,
            )
            .body(Body::empty())
            .unwrap()
    };
    let counts = StatusView {
        usable: 10,
        leased: 3,
        free: 7,
        bad: 1,
        lapsed: 0,
        waiting: 2,
        waiting_asking: 1,
    };

    let status = router(service.clone())
        .oneshot(internal(Request::get("/internal/browser-proxies/status")))
        .await
        .unwrap();
    assert_eq!(status.status(), StatusCode::OK);
    let status: StatusView = serde_json::from_str(&body_text(status).await).unwrap();
    assert_eq!(status, counts);

    let drain = router(service.clone())
        .oneshot(internal(Request::post("/internal/browser-proxies/drain")))
        .await
        .unwrap();
    assert_eq!(drain.status(), StatusCode::OK);
    let drain: DrainView = serde_json::from_str(&body_text(drain).await).unwrap();
    assert_eq!(
        drain,
        DrainView {
            assigned: 2,
            status: counts,
        }
    );
    assert_eq!(*service.drains.lock().unwrap(), 1);
}

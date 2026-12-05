use std::sync::Arc;

use axum::extract::FromRequestParts as _;
use axum::http::Request;
use axum::response::IntoResponse as _;
use macro_authorization_inbound::MacroAuthorizationState;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;
use {entity_access_core::models::AdminTeamRole, entity_access_core::models::EntityAccessReceipt};

use super::*;
use team_agents_core::browser_network::key::BrowserNetworkKey;
use team_agents_core::browser_proxies::{ImportReport, ImportedProxy, PoolCounts, RoundReport};

/// A pool that knows one computer's key and nothing else.
struct OneComputer(BrowserNetworkKey);

fn ada() -> ComputerCaller {
    ComputerCaller {
        agent: MacroUserIdStr::parse_from_str("macro|ada@agents.example.com")
            .unwrap()
            .into_owned(),
        team: Uuid::from_u128(7),
    }
}

impl BrowserProxyService for OneComputer {
    async fn computer(&self, key: &BrowserNetworkKey) -> Result<ComputerCaller, TeamAgentError> {
        if key.hash() == self.0.hash() {
            Ok(ada())
        } else {
            Err(TeamAgentError::Forbidden("unknown key"))
        }
    }
    async fn own_network(&self, _: ComputerCaller) -> Result<AgentBrowserNetwork, TeamAgentError> {
        unreachable!("only the extractor is tested")
    }
    async fn renew(
        &self,
        _: ComputerCaller,
        _: RenewLease,
    ) -> Result<LeaseRenewed, TeamAgentError> {
        unreachable!("only the extractor is tested")
    }
    async fn report_failed(&self, _: ComputerCaller, _: ProxyFailed) -> Result<(), TeamAgentError> {
        unreachable!("only the extractor is tested")
    }
    async fn import(&self, _: Vec<ImportedProxy>) -> Result<ImportReport, TeamAgentError> {
        unreachable!("only the extractor is tested")
    }
    async fn drain(&self) -> Result<u32, TeamAgentError> {
        unreachable!("only the extractor is tested")
    }
    async fn round(&self) -> RoundReport {
        unreachable!("only the extractor is tested")
    }
    async fn counts(&self) -> Result<PoolCounts, TeamAgentError> {
        unreachable!("only the extractor is tested")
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
        unreachable!("only the extractor is tested")
    }
}

async fn extract(
    key: &BrowserNetworkKey,
    headers: &[(&str, &str)],
) -> Result<ComputerCaller, StatusCode> {
    let state = BrowserNetworkRouterState {
        service: Arc::new(OneComputer(key.clone())),
        entity_access_service: Arc::new(()),
        authorization_state: MacroAuthorizationState::new(Arc::new(())),
    };
    let mut request = Request::builder().uri("/me/browser_network");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let (mut parts, ()) = request.body(()).unwrap().into_parts();
    BrowserNetworkComputer::from_request_parts(&mut parts, &state)
        .await
        .map(|BrowserNetworkComputer(caller)| caller)
        .map_err(|error| error.into_response().status())
}

#[tokio::test]
async fn only_the_computers_browser_network_key_gets_through() {
    let key = BrowserNetworkKey::mint();
    assert_eq!(
        extract(&key, &[("x-macro-browser-network-key", key.expose())]).await,
        Ok(ada())
    );
    // The agent's own Macro key, as its scripts send it, is refused.
    assert_eq!(
        extract(&key, &[("x-macro-user-api-key", "macro_agent_key")]).await,
        Err(StatusCode::FORBIDDEN)
    );
    assert_eq!(
        extract(&key, &[("authorization", "Bearer macro_agent_key")]).await,
        Err(StatusCode::FORBIDDEN)
    );
    // No key, a malformed one, or another computer's.
    assert_eq!(extract(&key, &[]).await, Err(StatusCode::FORBIDDEN));
    assert_eq!(
        extract(&key, &[("x-macro-browser-network-key", "mbn_short")]).await,
        Err(StatusCode::FORBIDDEN)
    );
    let other = BrowserNetworkKey::mint();
    assert_eq!(
        extract(&key, &[("x-macro-browser-network-key", other.expose())]).await,
        Err(StatusCode::FORBIDDEN)
    );
}

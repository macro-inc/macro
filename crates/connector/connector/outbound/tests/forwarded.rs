//! The core behind dev's callback forward: `ForwardedIds` plugged into the
//! service suites (every flow still works with `fwd.<key>.<port>.` in front
//! of each `state`), plus what the forward itself must hold: the state the
//! vendor gets carries the prefix and comes back whole, and a callback
//! without it, or with another key or port, is refused before any exchange.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use connector_core::model::{ConnectionId, Screen, SessionId, SessionOutcome};
use connector_core::ports::outbound::Ids;
use connector_outbound::system::{CallbackForward, ForwardedIds};
use connector_testkit::world::flow::{is_refused, query};
use connector_testkit::world::{Env, Implementation, InProcess, Inbound, PROD_ORIGIN};
use connector_testkit::{Consent, SeededIds, World, modes};

const FORWARD: &str = "bigpickle:8443";
const PREFIX: &str = "fwd.bigpickle.8443.";

/// The core in process with its session IDs forwarded.
struct Forwarded;

/// The environment's seeded `Ids`, shared.
struct Seeded(Arc<SeededIds>);

impl Ids for Seeded {
    fn connection_id(&self) -> ConnectionId {
        self.0.connection_id()
    }
    fn session_id(&self) -> SessionId {
        self.0.session_id()
    }
    fn token(&self, bytes: usize) -> String {
        self.0.token(bytes)
    }
}

fn forward() -> CallbackForward {
    CallbackForward::try_from(FORWARD.to_owned()).expect("a forward")
}

#[async_trait]
impl Implementation for Forwarded {
    async fn build(&self, env: &Env) -> Inbound {
        let mut ports = env.ports();
        ports.ids = Arc::new(ForwardedIds::new(Seeded(env.ids.clone()), &forward()));
        let service = Arc::new(connector_core::service::ConnectorService::new(
            ports,
            Arc::new(InProcess::catalog(env)),
            env.config.clone(),
        ));
        let inbound = InProcess.build(env).await;
        Inbound {
            connect: service.clone(),
            connections: service.clone(),
            proxy: service.clone(),
            hosted: service.clone(),
            housekeeping: service,
            metadata: inbound.metadata,
        }
    }
}

mod flows {
    connector_testkit::flows_suite!(super::Forwarded);
}

mod security {
    connector_testkit::security_suite!(super::Forwarded);
}

async fn world() -> World {
    World::new(&Forwarded, 7, PROD_ORIGIN, vec![modes::oauth_code()]).await
}

/// `query` with its `state` replaced by `state`.
fn with_state(query: &BTreeMap<String, String>, state: String) -> BTreeMap<String, String> {
    let mut query = query.clone();
    query.insert("state".into(), state);
    query
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forwarded_state_goes_to_the_vendor_and_comes_back_whole() {
    let world = world().await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let at = world.to_vendor(&ada, &mode, "alice").await;
    let sent = query(&at.url).get("state").cloned().expect("a state");
    assert!(sent.starts_with(PREFIX), "{sent}");

    let back = world
        .consent_at_vendor(&at, &Consent::approve("alice"))
        .expect("consent");
    assert_eq!(back.get("state"), Some(&sent), "the vendor echoes it");
    let res = world.arrive(back).await;
    assert!(matches!(res, Ok(Screen::Done { .. })), "{res:?}");
    assert_eq!(world.connections.rows().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_callback_without_the_prefix_or_for_another_key_or_port_is_refused() {
    let world = world().await;
    let mode = world.mode("oauth_code").clone();
    let name = mode.profile.name.clone();
    let ada = World::user("ada");
    let at = world.to_vendor(&ada, &mode, "alice").await;
    let back = world
        .consent_at_vendor(&at, &Consent::approve("alice"))
        .expect("consent");
    let state = back.get("state").cloned().expect("a state");
    let own = state.strip_prefix(PREFIX).expect("the prefix").to_owned();

    for bad in [
        own.clone(),
        format!("fwd.localhost.8443.{own}"),
        format!("fwd.bigpickle.8444.{own}"),
        format!("fwd.bigpickle.8443.fwd.bigpickle.8443.{own}"),
    ] {
        let res = world.arrive(with_state(&back, bad.clone())).await;
        assert!(is_refused(&res), "{bad}: {res:?}");
    }
    assert_eq!(world.vendor.stats(&name).code_exchanges, 0);
    assert!(world.connections.rows().is_empty());
    let outcome = world.outcome(&ada, &at.session.id).await;
    assert!(
        matches!(outcome, Ok(SessionOutcome::Pending)),
        "{outcome:?}"
    );

    // The refusals spent nothing: the real callback still connects.
    let res = world.arrive(back).await;
    assert!(matches!(res, Ok(Screen::Done { .. })), "{res:?}");
}

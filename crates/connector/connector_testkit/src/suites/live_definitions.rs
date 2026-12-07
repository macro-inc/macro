//! Every live definition in `connector_defs` runs the conformance journey
//! against a vendor built from itself, the way [`super::definitions`] runs
//! the testkit's fixture definitions. Parsing, the Connect app map and the
//! catalog's check are `connector_defs/tests/definitions.rs`'s own.
//!
//! All green: every definition passes its journey (own-client MCP servers,
//! Zendesk's per-account server and every hook included).

use crate::world::Implementation;

use crate::vendor::Consent;
use crate::world::call::is_mcp;
use crate::world::journey::FIRST_ACCOUNT;
use crate::world::{PROD_ORIGIN, journey};
use crate::{World, modes};
use connector_core::model::SessionOutcome;
use connector_core::provider_def::ProviderDef;

const SEED: u64 = 0xdef5;

fn all() -> Vec<ProviderDef> {
    connector_defs::definitions().unwrap_or_else(|e| panic!("{e}"))
}

/// Each definition as the testkit's conformance suite runs one: a vendor
/// built from the definition (`Profile::from_def`, via `modes::of_def`),
/// then the short journey (connect, call, expire,
/// refresh, revoke, reauth, second account, disconnect) with the
/// capabilities the definition implies. One world per definition: several
/// share hosts (Google's token endpoint, Atlassian's MCP server), which one
/// fake vendor can't split. Every failure is reported by file name.
pub async fn every_definition_passes_the_journey_against_its_own_vendor(imp: &dyn Implementation) {
    let defs = all();
    let mut failures = Vec::new();
    for def in &defs {
        let file = format!("definitions/{}.yaml", def.id.0);
        let name: &'static str = Box::leak(def.id.0.clone().into_boxed_str());
        let mode = match modes::of_def(name, def.clone(), &defs) {
            Ok(mode) => mode,
            Err(e) => {
                failures.push(format!("{file}: no vendor can play it: {e}"));
                continue;
            }
        };
        let world = World::new(imp, SEED, PROD_ORIGIN, vec![mode.clone()]).await;
        if let Err(e) = journey::short(&world, &mode).await {
            failures.push(format!("{file}: {e}"));
        }
        world.assert_no_canary_leaked();
    }
    assert!(
        failures.is_empty(),
        "{} of {} definitions fail:\n{}",
        failures.len(),
        defs.len(),
        failures.join("\n")
    );
}

/// Every MCP definition (connect `mcp_oauth`, or an own-client app with an
/// `mcp_endpoint`) against a stateful server (`Profile::mcp_sessions`, as
/// Pipedrive's, Calendly's and Coda's are): it connects, and a caller's
/// session runs through the proxy with the server's session ID.
pub async fn every_mcp_definition_connects_to_a_stateful_server(imp: &dyn Implementation) {
    let defs = all();
    let mut failures = Vec::new();
    let mut tried = 0;
    for def in &defs {
        let file = format!("definitions/{}.yaml", def.id.0);
        let name: &'static str = Box::leak(def.id.0.clone().into_boxed_str());
        let Ok(mut mode) = modes::of_def(name, def.clone(), &defs) else {
            // The journey case reports a definition no vendor can play.
            continue;
        };
        if !is_mcp(&mode) {
            continue;
        }
        tried += 1;
        mode.profile = mode.profile.mcp_sessions(true);
        let world = World::new(imp, SEED, PROD_ORIGIN, vec![mode.clone()]).await;
        let user = World::user(&format!("stateful.{name}"));
        let run = world
            .connect(&user, &mode, &Consent::approve(FIRST_ACCOUNT))
            .await;
        let Ok(SessionOutcome::Connected(conn)) = &run.outcome else {
            failures.push(format!("{file}: connect: {:?}", run.outcome));
            continue;
        };
        match world.mcp_session(&user, &conn.id, &mode).await {
            Ok(session) if session.id.is_some() => {}
            Ok(_) => failures.push(format!("{file}: no session ID reached the caller")),
            Err(e) => failures.push(format!("{file}: {e}")),
        }
        world.assert_no_canary_leaked();
    }
    assert!(tried > 0, "no MCP definitions");
    assert!(
        failures.is_empty(),
        "{} of {tried} MCP definitions fail on a stateful server:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

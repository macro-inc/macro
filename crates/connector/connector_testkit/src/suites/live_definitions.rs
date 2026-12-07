//! Every live definition in `connector_defs` runs the conformance journey
//! against a vendor built from itself, the way [`super::definitions`] runs
//! the testkit's fixture definitions. Parsing, the Connect app map and the
//! catalog's check are `connector_defs/tests/definitions.rs`'s own.
//!
//! All green: every definition passes its journey (own-client MCP servers,
//! Zendesk's per-account server and every hook included).

use crate::world::Implementation;

use crate::world::{PROD_ORIGIN, journey};
use crate::{World, modes};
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

//! Every definition in `definitions/` loads, is checked by the catalog, and
//! runs the conformance journey against a vendor built from itself, the way
//! `connector_testkit/tests/definitions.rs` runs its fixture definitions.
//!
//! All green: every definition parses, maps from a Connect row, passes the
//! catalog's check, and passes its journey (own-client MCP servers,
//! Zendesk's per-account server and every hook included).

use std::collections::BTreeSet;
use std::sync::Arc;

use connector_core::catalog::{CatalogEnv, DefinitionCatalog};
use connector_core::model::{
    ClientAuth, ClientId, ClientSet, OAuthClient, ProviderId, ProviderSecrets, Secret,
};
use connector_core::provider_def::{ConnectDef, ProviderDef};
use connector_testkit::adapters::{MemClientRegistry, MemSecrets};
use connector_testkit::clock::ManualClock;
use connector_testkit::world::{PROD_ORIGIN, journey, parse};
use connector_testkit::{World, defs, modes};

const SEED: u64 = 0xdef5;

/// Macro Connect's apps with `status = "live"` at macro-connect 30d466b.
const LIVE_APPS: usize = 56;
/// The definitions they became (GAPS.md: Datadog's sites, Granola's key).
const DEFINITIONS: usize = 64;

fn all() -> Vec<ProviderDef> {
    connector_defs::definitions().unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn every_definition_parses_and_is_named_by_its_id() {
    let defs = all();
    assert_eq!(defs.len(), DEFINITIONS, "one file per provider");
    for ((stem, _), def) in connector_defs::files().iter().zip(&defs) {
        assert_eq!(def.id.0, *stem, "definitions/{stem}.yaml");
        assert!(
            def.id
                .0
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "{stem}: a provider ID is lowercase letters, digits and dashes"
        );
    }
}

#[test]
fn every_live_connect_app_maps_to_a_definition() {
    let defs = all();
    let ids: BTreeSet<&str> = defs.iter().map(|d| d.id.0.as_str()).collect();
    let apps = connector_defs::connect_apps().unwrap_or_else(|e| panic!("{e}"));
    let registry: BTreeSet<&str> = apps
        .iter()
        .map(|a| a.app_id.as_str())
        .filter(|a| !a.contains(':'))
        .collect();
    assert_eq!(registry.len(), LIVE_APPS, "{registry:?}");
    let api_rows: Vec<&str> = apps
        .iter()
        .map(|a| a.app_id.as_str())
        .filter(|a| a.ends_with(":api"))
        .collect();
    assert_eq!(api_rows, ["jira:api", "notion:api"]);
    for app in &apps {
        assert!(
            ids.contains(app.provider.0.as_str()),
            "{}: {}",
            app.app_id,
            app.provider.0
        );
    }
    // Every definition is some row's provider (or a key beside one), or a
    // Datadog site no row has used yet.
    let used: BTreeSet<&str> = apps
        .iter()
        .flat_map(|a| std::iter::once(&a.provider).chain(a.api_key_provider.as_ref()))
        .map(|p| p.0.as_str())
        .collect();
    let unused: Vec<&&str> = ids.difference(&used).collect();
    assert!(
        unused.is_empty(),
        "definitions no Connect row maps to: {unused:?}"
    );
}

/// Synthetic provider secrets, under each definition's app owner: an own
/// client for OAuth code definitions, nothing for MCP authorization (CIMD
/// or DCR) and forms.
fn synthetic_secrets(defs: &[ProviderDef]) -> Arc<MemSecrets> {
    let store = Arc::new(MemSecrets::new());
    for def in defs {
        let owner = defs::app_owner(def, defs).unwrap_or_else(|e| panic!("{e}"));
        if owner != def.id {
            continue;
        }
        let secrets = match &def.connect {
            Some(ConnectDef::Oauth2Code { .. }) => ProviderSecrets {
                clients: Some(ClientSet {
                    current: OAuthClient {
                        id: ClientId(format!("{}-client", def.id.0)),
                        secret: Some(Secret(format!("{}-secret", def.id.0))),
                        auth: ClientAuth::Basic,
                    },
                    retired: vec![],
                }),
                keys: Default::default(),
            },
            _ => ProviderSecrets::default(),
        };
        store.put(ProviderId(def.id.0.clone()), secrets);
    }
    store
}

#[tokio::test]
async fn the_catalog_check_passes_for_every_definition_with_synthetic_secrets() {
    let defs = all();
    let catalog = DefinitionCatalog::new(
        defs.clone(),
        CatalogEnv {
            secrets: synthetic_secrets(&defs),
            clients: Arc::new(MemClientRegistry::new()),
            clock: Arc::new(ManualClock::default()),
            public_origin: parse(PROD_ORIGIN),
        },
    );
    assert_eq!(catalog.check().await, Ok(()));
}

/// Each definition as the testkit's conformance suite runs one: a vendor
/// built from the definition (`Profile::from_def`, via `modes::of_def`),
/// the catalog's check, then the short journey (connect, call, expire,
/// refresh, revoke, reauth, second account, disconnect) with the
/// capabilities the definition implies. One world per definition: several
/// share hosts (Google's token endpoint, Atlassian's MCP server), which one
/// fake vendor can't split. Every failure is reported by file name.
#[tokio::test]
async fn every_definition_passes_the_journey_against_its_own_vendor() {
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
        let world = World::new(SEED, PROD_ORIGIN, vec![mode.clone()]);
        if let Err(e) = world.catalog.check().await {
            failures.push(format!("{file}: the catalog refused it: {e:?}"));
            continue;
        }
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

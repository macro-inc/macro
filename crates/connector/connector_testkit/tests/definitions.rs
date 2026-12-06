//! Definition conformance: every definition in `fixtures/definitions` loads
//! and works, so a typo in one file can't ship.
//!
//! The catalog checks all of them at once (`DefinitionCatalog::check`), and
//! each then runs the journey (connect → call → refresh if its credential
//! expires → disconnect) against a vendor built from the definition itself
//! (`Profile::from_def`: its URLs, auth style, token path, identify
//! pointers). The suite reports every failing definition by file name. A
//! definition with mistakes, or without its provider secrets, fails the
//! check naming them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use connector_core::catalog::{CatalogEnv, DefinitionCatalog};
use connector_core::model::{
    ClientAuth, ClientId, ClientSet, ConnectTarget, Error, OAuthClient, ProviderSecrets, Secret,
};
use connector_core::provider_def::ProviderDef;
use connector_testkit::adapters::{MemClientRegistry, MemSecrets};
use connector_testkit::clock::ManualClock;
use connector_testkit::modes::Mode;
use connector_testkit::vendor::Profile;
use connector_testkit::world::{PROD_ORIGIN, journey, parse};
use connector_testkit::{World, defs};

const SEED: u64 = 0xdef;

/// A definition with a mistake in nearly every part.
const WITH_MISTAKES: &str = r#"
id: acme
name: Acme
connect:
  kind: oauth2_code
  authorize_url: "https://{tenant}.acme.com/authorize"
  token_url: "https://{tenant}.acme.com/token"
  params: { state: fixed }
  scopes: ["read write"]
  ask_first:
    - { name: tenant, label: Tenant }
api:
  hosts: ["{region}.api.acme.com"]
  auth: { kind: header, name: X-Key, template: "{key}" }
  headers: { Authorization: Basic abc }
identify: { request: FETCH me, account_id: id, label: /name }
hooks: { classify: acme_magic, colour: blue }
"#;

fn load() -> Vec<(PathBuf, ProviderDef)> {
    defs::load_dir(&defs::fixtures_dir()).unwrap_or_else(|e| panic!("{e}"))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A catalog of `defs` with these provider secrets, outside any world.
fn catalog(
    defs: Vec<ProviderDef>,
    secrets: Vec<(ProviderDef, ProviderSecrets)>,
) -> DefinitionCatalog {
    let store = Arc::new(MemSecrets::new());
    for (def, s) in secrets {
        store.put(def.id, s);
    }
    DefinitionCatalog::new(
        defs,
        CatalogEnv {
            secrets: store,
            clients: Arc::new(MemClientRegistry::new()),
            clock: Arc::new(ManualClock::default()),
            public_origin: parse(PROD_ORIGIN),
        },
    )
}

fn oauth_secrets() -> ProviderSecrets {
    ProviderSecrets {
        clients: Some(ClientSet {
            current: OAuthClient {
                id: ClientId("acme-client".into()),
                secret: Some(Secret("acme-secret".into())),
                auth: ClientAuth::Basic,
            },
            retired: vec![],
        }),
        keys: Default::default(),
    }
}

#[test]
fn fixture_check_every_definition_parses_and_is_named_by_its_id() {
    let defs = load();
    assert!(defs.len() >= 3, "notion, slack and shopify at least");
    for (path, def) in &defs {
        assert_eq!(def.id.0, stem(path), "{}", file_name(path));
    }
}

#[tokio::test]
async fn every_definition_loads_and_passes_the_journey_against_its_own_vendor() {
    let mut failures = Vec::new();
    let mut modes: Vec<(String, Mode)> = Vec::new();
    for (path, def) in load() {
        let file = file_name(&path);
        match Profile::from_def(&def) {
            Ok(profile) => modes.push((
                file,
                Mode {
                    name: Box::leak(stem(&path).into_boxed_str()),
                    target: ConnectTarget::Provider(def.id.clone()),
                    def: Some(def),
                    profile,
                },
            )),
            Err(e) => failures.push(format!("{file}: no vendor can play it: {e}")),
        }
    }
    let world = World::new(
        SEED,
        PROD_ORIGIN,
        modes.iter().map(|(_, m)| m.clone()).collect(),
    );

    if let Err(e) = world.catalog.check().await {
        failures.push(format!("the catalog refused the definitions: {e:?}"));
    }
    for (file, mode) in &modes {
        if let Err(e) = journey::short(&world, mode).await {
            failures.push(format!("{file}: {e}"));
        }
    }
    assert!(
        failures.is_empty(),
        "failing definitions:\n{}",
        failures.join("\n")
    );
    world.assert_no_canary_leaked();
}

#[tokio::test]
async fn a_definition_with_mistakes_fails_the_check_with_every_problem_named() {
    let def = defs::parse(WITH_MISTAKES).expect("it parses: the mistakes are in meaning");
    let catalog = catalog(vec![def.clone()], vec![(def, oauth_secrets())]);
    match catalog.check().await {
        Err(Error::Invalid(problems)) => {
            for named in ["acme", "acme_magic", "colour", "region", "Authorization"] {
                assert!(
                    problems.contains(named),
                    "the check names `{named}` among every problem: {problems}"
                );
            }
        }
        other => panic!("expected Invalid with every problem, got {other:?}"),
    }
}

#[tokio::test]
async fn a_definition_without_its_provider_secrets_fails_the_check() {
    let defs: Vec<ProviderDef> = load().into_iter().map(|(_, d)| d).collect();
    let notion = defs
        .iter()
        .find(|d| d.id.0 == "notion")
        .expect("notion.yaml")
        .clone();
    // Every definition's secrets but notion's.
    let secrets = defs
        .iter()
        .filter(|d| d.id != notion.id)
        .map(|d| (d.clone(), oauth_secrets()))
        .collect();
    match catalog(defs, secrets).check().await {
        Err(Error::Invalid(problems)) => {
            assert!(
                problems.contains("notion"),
                "names the provider: {problems}"
            )
        }
        other => panic!("expected Invalid naming notion, got {other:?}"),
    }
}

#[tokio::test]
async fn a_good_catalog_passes_the_check() {
    let defs: Vec<ProviderDef> = load().into_iter().map(|(_, d)| d).collect();
    let secrets = defs.iter().map(|d| (d.clone(), oauth_secrets())).collect();
    assert_eq!(catalog(defs, secrets).check().await, Ok(()));
}

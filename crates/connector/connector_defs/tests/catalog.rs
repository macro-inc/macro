//! `DefinitionCatalog::check`, the in-process catalog's own: what no
//! inbound port can be asked, so not in the generic suites. The catalog
//! `InProcess` runs on accepts every live definition (with synthetic
//! secrets, and each alone with its vendor's) and every testkit fixture
//! definition; a definition with mistakes, or without its provider
//! secrets, fails the check naming every problem and where it is.
//!
//! Aliases: a definition naming another as `alias` may leave out any
//! section and inherits it ([`defs::resolve`]); the check reports a
//! definition missing `connect` with no alias, an alias to an unknown
//! provider, and an alias cycle.

use std::path::PathBuf;
use std::sync::Arc;

use connector_core::catalog::{CatalogEnv, DefinitionCatalog};
use connector_core::model::{
    ClientAuth, ClientId, ClientSet, Error, OAuthClient, ProviderId, ProviderSecrets, Secret,
};
use connector_core::provider_def::{ConnectDef, ProviderDef};
use connector_testkit::adapters::{MemClientRegistry, MemSecrets};
use connector_testkit::clock::ManualClock;
use connector_testkit::defs;
use connector_testkit::modes;
use connector_testkit::suites::definitions;
use connector_testkit::world::{Env, InProcess, PROD_ORIGIN, parse};

/// The fixture definitions' seed, as the testkit's definitions suite uses.
const SEED: u64 = 0xdef;
/// The live definitions' seed, as the live definitions suite uses.
const LIVE_SEED: u64 = 0xdef5;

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
  base_url: "https://{region}.api.acme.com"
  auth: { kind: header, name: X-Key, template: "{key}" }
  headers: { Authorization: Basic abc }
identify: { request: FETCH me, account_id: id, label: /name }
hooks: { classify: acme_magic, colour: blue }
"#;

fn load() -> Vec<(PathBuf, ProviderDef)> {
    defs::load_dir(&defs::fixtures_dir()).unwrap_or_else(|e| panic!("{e}"))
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

/// The catalog `InProcess` runs on, of every fixture definition with the
/// secrets their vendors installed, passes `DefinitionCatalog::check` (the
/// suite's journey case runs them; this is the check it used to start with).
#[tokio::test]
async fn the_catalog_accepts_every_fixture_definition() {
    let mut failures = Vec::new();
    let modes = definitions::definition_modes(&mut failures);
    let env = Env::new(
        SEED,
        PROD_ORIGIN,
        modes.into_iter().map(|(_, m)| m).collect(),
    );
    if let Err(e) = InProcess::catalog(&env).check().await {
        failures.push(format!("the catalog refused the definitions: {e:?}"));
    }
    assert!(
        failures.is_empty(),
        "failing definitions:\n{}",
        failures.join("\n")
    );
}

/// Every mistake planted in [`WITH_MISTAKES`]: the field path a problem
/// must name (dotted from the definition's root, as the file spells it; a
/// key or index may follow), and the key or value that is wrong where the
/// path stops short of it. Each pair matches only its own problem.
const PLANTED: [(&str, &str); 9] = [
    // The service sets `state`; a definition may not override it.
    ("connect.params", "state"),
    // A scope with a space smuggles in a second one.
    ("connect.scopes", ""),
    // `FETCH me` is not `GET /path` or `POST /path`.
    ("identify.request", ""),
    // `id` is not a JSON pointer.
    ("identify.account_id", ""),
    // A token goes in as `{token}`; `{key}` is nothing a token fills.
    ("api.auth", ""),
    // No classify hook has that name.
    ("hooks", "acme_magic"),
    // No part has that name.
    ("hooks", "colour"),
    // Nothing saves a `region` while connecting.
    ("api.base_url", "region"),
    // A fixed header may not set the credential's header.
    ("api.headers", "Authorization"),
];

#[test]
fn fixture_check_every_planted_mistake_is_in_the_definition() {
    let def = defs::parse(WITH_MISTAKES).expect("it parses: the mistakes are in meaning");
    let Some(ConnectDef::Oauth2Code { params, scopes, .. }) = &def.connect else {
        panic!("the planted definition is OAuth code");
    };
    assert!(params.contains_key("state"));
    assert!(scopes.iter().any(|s| s.0.contains(' ')));
    let identify = def.identify.as_ref().expect("identify");
    assert!(!identify.request.starts_with("GET /"));
    assert!(!identify.account_id.starts_with('/'));
    assert_eq!(
        def.hooks.get("classify").map(String::as_str),
        Some("acme_magic")
    );
    assert!(def.hooks.contains_key("colour"));
    let api = def.api.as_ref().expect("api");
    assert!(api.base_url.contains("{region}"));
    assert!(api.headers.contains_key("Authorization"));
    let distinct: std::collections::BTreeSet<_> = PLANTED.iter().collect();
    assert_eq!(distinct.len(), PLANTED.len(), "one entry per mistake");
}

#[tokio::test]
async fn a_definition_with_mistakes_fails_the_check_with_every_problem_named() {
    let def = defs::parse(WITH_MISTAKES).expect("it parses: the mistakes are in meaning");
    let catalog = catalog(vec![def.clone()], vec![(def, oauth_secrets())]);
    match catalog.check().await {
        Err(Error::Invalid(problems)) => {
            // One problem per line when there are lines; otherwise the
            // whole text must hold both.
            let missing: Vec<String> = PLANTED
                .iter()
                .filter(|(path, word)| {
                    !problems
                        .lines()
                        .any(|line| line.contains(path) && line.contains(word))
                })
                .map(|(path, word)| format!("{path} {word}").trim_end().to_owned())
                .collect();
            assert!(
                missing.is_empty(),
                "the check collects every problem and says where each is; missing {missing:?} in:\n{problems}"
            );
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

/// The Google-like mode's definition and its alias's, as their files say.
fn parent_and_alias() -> (ProviderDef, ProviderDef) {
    let parent = modes::oauth_pkce_rotating().def.expect("a definition");
    let alias = modes::oauth_alias().def.expect("a definition");
    (parent, alias)
}

#[test]
fn fixture_check_an_alias_omitting_sections_parses_and_resolve_fills_them_from_its_parent() {
    let (parent, alias) = parent_and_alias();
    assert_eq!(alias.alias.as_ref(), Some(&parent.id));
    assert!(
        alias.connect.is_none() && alias.identify.is_none(),
        "the alias leaves connect and identify out"
    );
    let resolved = defs::resolve(&alias, &[parent.clone(), alias.clone()]).expect("it resolves");
    assert_eq!(resolved.id, alias.id, "the alias keeps its own ID");
    assert_eq!(resolved.name, alias.name);
    assert_eq!(
        format!("{:?}", resolved.connect),
        format!("{:?}", parent.connect),
        "connect comes from the parent"
    );
    assert_eq!(
        format!("{:?}", resolved.identify),
        format!("{:?}", parent.identify),
        "identify comes from the parent"
    );
    assert_eq!(resolved.hooks, parent.hooks);
    let own = |d: &ProviderDef| d.api.as_ref().map(|a| a.base_url.clone());
    assert_eq!(own(&resolved), own(&alias), "the alias's own base URL");
    assert_ne!(own(&resolved), own(&parent));
    assert_eq!(
        defs::app_owner(&alias, std::slice::from_ref(&parent)),
        Ok(parent.id.clone()),
        "the alias uses its parent's OAuth app"
    );
}

/// A catalog of `defs`, each with OAuth secrets, checked: the problems.
async fn check_problems(defs: Vec<ProviderDef>) -> String {
    let secrets = defs.iter().map(|d| (d.clone(), oauth_secrets())).collect();
    match catalog(defs, secrets).check().await {
        Err(Error::Invalid(problems)) => problems,
        other => panic!("expected Invalid with every problem, got {other:?}"),
    }
}

#[tokio::test]
async fn the_check_reports_a_missing_connect_an_unknown_alias_and_an_alias_cycle() {
    let (parent, _) = parent_and_alias();
    let parse = |text: &str| defs::parse(text).unwrap_or_else(|e| panic!("{e}"));
    let mut orphan = parent.clone();
    orphan.id = connector_core::model::ProviderId("orphan".into());
    orphan.connect = None;
    let defs = vec![
        parent,
        orphan,
        parse("id: stray\nname: Stray\nalias: nowhere\n"),
        parse("id: loop_a\nname: Loop A\nalias: loop_b\n"),
        parse("id: loop_b\nname: Loop B\nalias: loop_a\n"),
    ];
    let problems = check_problems(defs).await;
    // (what the problem names: the definition, the field, the culprit)
    let expected: [(&str, &[&str]); 3] = [
        ("a missing connect with no alias", &["orphan", "connect"]),
        (
            "an alias to an unknown provider",
            &["stray", "alias", "nowhere"],
        ),
        ("an alias cycle", &["alias", "loop_a", "loop_b"]),
    ];
    let missing: Vec<&str> = expected
        .iter()
        .filter(|(_, words)| {
            !problems
                .lines()
                .any(|line| words.iter().all(|w| line.contains(w)))
        })
        .map(|(what, _)| *what)
        .collect();
    assert!(
        missing.is_empty(),
        "the check reports each alias problem on its own line; missing {missing:?} in:\n{problems}"
    );
}

fn live() -> Vec<ProviderDef> {
    connector_defs::definitions().unwrap_or_else(|e| panic!("{e}"))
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
    let defs = live();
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

/// Each definition alone, in the environment the journey case gives it
/// (its own vendor, the secrets that vendor installed): the catalog
/// `InProcess` runs on passes `DefinitionCatalog::check`. The generic
/// journey case ([`connector_testkit::suites::live_definitions`]) can't ask
/// the catalog, so this check, which it used to start with, lives here.
#[tokio::test]
async fn each_definitions_catalog_check_passes_with_its_vendors_secrets() {
    let defs = live();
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
        let env = Env::new(LIVE_SEED, PROD_ORIGIN, vec![mode]);
        if let Err(e) = InProcess::catalog(&env).check().await {
            failures.push(format!("{file}: the catalog refused it: {e:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} definitions fail:\n{}",
        failures.len(),
        defs.len(),
        failures.join("\n")
    );
}

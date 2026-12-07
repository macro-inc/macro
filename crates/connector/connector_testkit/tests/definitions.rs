//! Definition conformance: every definition in `fixtures/definitions` loads
//! and works, so a typo in one file can't ship.
//!
//! The catalog checks all of them at once (`DefinitionCatalog::check`), and
//! each then runs the whole journey of the flows suite (connect → call →
//! token expires → refresh → grant revoked → `NeedsReauth` → reconnect →
//! second account → disconnect) against a vendor built from the definition
//! itself (`Profile::from_def`: its URLs, auth style, token path, identify
//! pointers), with the capabilities the definition implies
//! (`caps::for_def`): a wrong revoke URL, classify hook or config pointer
//! fails the step that uses it. The suite reports every failing definition
//! by file name. A definition with mistakes, or without its provider
//! secrets, fails the check naming every problem and where it is.
//!
//! Aliases: a definition naming another as `alias` may leave out any
//! section and inherits it ([`defs::resolve`]); the check reports a
//! definition missing `connect` with no alias, an alias to an unknown
//! provider, and an alias cycle.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use connector_core::catalog::{CatalogEnv, DefinitionCatalog};
use connector_core::model::{
    ClientAuth, ClientId, ClientSet, Credential, Error, OAuthClient, ProviderSecrets, Secret,
};
use connector_core::ports::outbound::Vault;
use connector_core::provider_def::{ConnectDef, ProviderDef};
use connector_testkit::adapters::{MemClientRegistry, MemSecrets};
use connector_testkit::clock::ManualClock;
use connector_testkit::modes::{self, Mode};
use connector_testkit::world::caps::for_def;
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
  base_url: "https://{region}.api.acme.com"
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

/// Each definition as a mode played by `Profile::from_def`, untuned (an
/// alias by its app owner's vendor; see `modes::of_def`), by file name;
/// definitions that don't resolve or that no vendor can play go to
/// `failures`.
fn definition_modes(failures: &mut Vec<String>) -> Vec<(String, Mode)> {
    let loaded = load();
    let all: Vec<ProviderDef> = loaded.iter().map(|(_, d)| d.clone()).collect();
    let mut out = Vec::new();
    for (path, def) in loaded {
        let file = file_name(&path);
        match modes::of_def(Box::leak(stem(&path).into_boxed_str()), def, &all) {
            Ok(mode) => out.push((file, mode)),
            Err(e) => failures.push(format!("{file}: no vendor can play it: {e}")),
        }
    }
    out
}

/// The capabilities `caps::for_def` reads off a definition are what its
/// vendor really does: a grant made directly against the vendor (as the old
/// service made them) expires, and carries a refresh token, exactly when
/// the capabilities say. Only OAuth code definitions without fields asked
/// first can be granted that way; the others are skipped by name.
#[tokio::test]
async fn fixture_check_capabilities_read_off_each_definition_match_its_vendor() {
    let mut failures = Vec::new();
    let modes = definition_modes(&mut failures);
    assert!(failures.is_empty(), "{failures:?}");
    let world = World::new(
        SEED,
        PROD_ORIGIN,
        modes.iter().map(|(_, m)| m.clone()).collect(),
    );
    let mut checked = Vec::new();
    for (file, mode) in &modes {
        let def = mode.resolved.as_ref().expect("a definition");
        match &def.connect {
            Some(ConnectDef::Oauth2Code { ask_first, .. }) if ask_first.is_empty() => {}
            _ => continue, // no direct grant for this kind: covered by the journey
        }
        let caps = for_def(def);
        let user = World::user(&format!("caps.{}", mode.name));
        let client = world.installed[&mode.profile.name]
            .clients
            .as_ref()
            .expect("an OAuth vendor installs clients")
            .current
            .clone();
        let conn = world.legacy_grant(&user, mode, "alice", &client).await;
        let row = world.stored(&conn.id);
        assert_eq!(
            row.expires_at.is_some(),
            caps.expires,
            "{file}: the vendor's tokens expire: {:?}",
            row.expires_at
        );
        let credential = world
            .vault
            .open(&user, &conn.id, &row.sealed)
            .await
            .expect("the grant opens");
        let Credential::Token { refresh, .. } = credential else {
            panic!("{file}: an OAuth grant is a token");
        };
        assert_eq!(
            refresh.is_some(),
            caps.refreshes,
            "{file}: the vendor issues refresh tokens"
        );
        checked.push(file.clone());
    }
    assert!(
        checked.len() >= 2,
        "notion and slack at least are checked: {checked:?}"
    );
}

#[tokio::test]
async fn every_definition_loads_and_passes_the_journey_against_its_own_vendor() {
    let mut failures = Vec::new();
    let modes = definition_modes(&mut failures);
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

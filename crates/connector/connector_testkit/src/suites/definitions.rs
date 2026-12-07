//! Definition conformance: every definition in `fixtures/definitions` runs
//! the whole journey of the flows suite (connect → call → token expires →
//! refresh → grant revoked → `NeedsReauth` → reconnect → second account →
//! disconnect) against a vendor built from the definition itself
//! (`Profile::from_def`: its URLs, auth style, token path, identify
//! pointers), with the capabilities the definition implies
//! (`caps::for_def`): a wrong revoke URL, classify hook or config pointer
//! fails the step that uses it. The suite reports every failing definition
//! by file name. The catalog's own check of them is an implementation test
//! (`connector_defs/tests/catalog.rs`).

use crate::world::Implementation;
use std::path::{Path, PathBuf};

use crate::modes::{self, Mode};
use crate::world::caps::for_def;
use crate::world::{PROD_ORIGIN, journey};
use crate::{World, defs};
use connector_core::model::Credential;
use connector_core::ports::outbound::Vault;
use connector_core::provider_def::{ConnectDef, ProviderDef};

const SEED: u64 = 0xdef;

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

/// Each definition as a mode played by `Profile::from_def`, untuned (an
/// alias by its app owner's vendor; see `modes::of_def`), by file name;
/// definitions that don't resolve or that no vendor can play go to
/// `failures`.
pub fn definition_modes(failures: &mut Vec<String>) -> Vec<(String, Mode)> {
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
pub async fn fixture_check_capabilities_read_off_each_definition_match_its_vendor(
    imp: &dyn Implementation,
) {
    let mut failures = Vec::new();
    let modes = definition_modes(&mut failures);
    assert!(failures.is_empty(), "{failures:?}");
    let world = World::new(
        imp,
        SEED,
        PROD_ORIGIN,
        modes.iter().map(|(_, m)| m.clone()).collect(),
    )
    .await;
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

/// Every definition loads and passes the journey against its own vendor.
pub async fn every_definition_loads_and_passes_the_journey_against_its_own_vendor(
    imp: &dyn Implementation,
) {
    let mut failures = Vec::new();
    let modes = definition_modes(&mut failures);
    let world = World::new(
        imp,
        SEED,
        PROD_ORIGIN,
        modes.iter().map(|(_, m)| m.clone()).collect(),
    )
    .await;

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

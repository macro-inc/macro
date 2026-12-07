//! [`Env`]: everything a service suite runs against except the service.

use std::collections::BTreeMap;
use std::sync::Arc;

use connector_core::catalog::CatalogEnv;
use connector_core::model::{
    ConnectOptions, ConnectionId, MacroUserId, ProviderId, ProviderSecrets, StoredConnection,
};
use connector_core::provider_def::ProviderDef;
use connector_core::service::{AliasOrigin, Ports, ServiceConfig};
use url::Url;

use super::{CALLBACK_PATH, CLIENT_METADATA_PATH, WEB_CALLBACK, WEB_ORIGIN, parse};
use crate::adapters::{
    FakeVault, MemClientRegistry, MemConnectionRepo, MemRefreshLock, MemSecrets, MemSessionRepo,
    RecordingAudit, RecordingEvents, TestMacroTokens,
};
use crate::canary::Canaries;
use crate::clock::{ManualClock, T0};
use crate::ids::SeededIds;
use crate::modes::{self, Mode};
use crate::vendor::FakeVendor;

/// The test environment, seeded: time, randomness, canaries, the vendors,
/// an in-memory adapter for every outbound port, the service's config and
/// the installed modes. An [`Implementation`](super::Implementation) builds
/// the service on it; suites observe what happened through its fakes.
pub struct Env {
    /// The seed everything random came from.
    pub seed: u64,
    /// The service's settings. An implementation must run with exactly these.
    pub config: ServiceConfig,
    /// Time.
    pub clock: Arc<ManualClock>,
    /// Randomness.
    pub ids: Arc<SeededIds>,
    /// Every fake secret.
    pub canaries: Canaries,
    /// Every vendor: the service's `Transport`.
    pub vendor: FakeVendor,
    /// Connection rows.
    pub connections: Arc<MemConnectionRepo>,
    /// Connect sessions.
    pub sessions: Arc<MemSessionRepo>,
    /// The vault.
    pub vault: Arc<FakeVault>,
    /// Provider secrets.
    pub secrets: Arc<MemSecrets>,
    /// MCP client registrations.
    pub clients: Arc<MemClientRegistry>,
    /// The refresh lock.
    pub refresh_lock: Arc<MemRefreshLock>,
    /// Events sent to Macro.
    pub events: Arc<RecordingEvents>,
    /// Audit entries.
    pub audit: Arc<RecordingAudit>,
    /// Macro login tokens, for an implementation behind Macro's auth.
    pub tokens: Arc<TestMacroTokens>,
    /// The installed modes, in the order given.
    pub modes: Vec<Mode>,
    /// The service's OAuth callback, `{origin}/v1/oauth/callback`, built
    /// here from the origin string: every vendor holds it byte for byte,
    /// except the vendors of modes an alias holds the callback for.
    pub callback: Url,
    /// The callback each installed mode's vendor holds, by mode name:
    /// `{alias}/v1/oauth/callback` for the modes an alias origin is the
    /// callback for (see [`Env::with_aliases`]), else [`Env::callback`].
    pub callbacks: BTreeMap<String, Url>,
    /// What each vendor's install returned, by vendor name. Modes sharing
    /// a vendor (an alias sharing its parent's OAuth app) share one install.
    pub installed: BTreeMap<String, ProviderSecrets>,
}

impl Env {
    /// An environment on `origin` at `T0`, seeded with `seed`, with `modes`
    /// installed: definitions for the catalog ([`Env::defs`], as their
    /// files say, aliases unresolved), profiles in the vendor (one vendor
    /// per profile name, serving every API of the modes it plays; see
    /// [`modes::vendors`]), and provider secrets in `secrets` under the ID
    /// of the provider whose OAuth app they are ([`modes::app_owner`]): an
    /// alias that inherits its `connect` gets none of its own, so the
    /// catalog must reach its parent's app through the alias. Panics if an
    /// alias's parent isn't installed too.
    pub fn new(seed: u64, origin: &str, modes: Vec<Mode>) -> Env {
        Env::with_aliases(seed, origin, &[], modes)
    }

    /// [`Env::new`] for a deployment that also answers on other public
    /// hosts: each alias is `(origin, mode names)`, and the vendor of each
    /// named mode is installed holding `{alias origin}/v1/oauth/callback`
    /// instead of the public origin's callback (dev's legacy
    /// `connect-dev.macro.com`, still the callback some vendors hold). The
    /// service gets them as `ServiceConfig::alias_origins`, by provider ID.
    /// Every callback is built here from the origin strings, never asked of
    /// the service. Panics if a named mode isn't installed or is an MCP
    /// server named by URL (its provider ID is the catalog's to derive).
    pub fn with_aliases(
        seed: u64,
        origin: &str,
        aliases: &[(&str, &[&str])],
        modes: Vec<Mode>,
    ) -> Env {
        let origin = origin.trim_end_matches('/');
        let public_origin = parse(origin);
        let callback = parse(&format!("{origin}{CALLBACK_PATH}"));

        let mut alias_origins = Vec::new();
        let mut alias_callback: BTreeMap<&str, Url> = BTreeMap::new();
        for (alias, names) in aliases {
            let alias = alias.trim_end_matches('/');
            let mut callback_for: Vec<ProviderId> = Vec::new();
            for name in *names {
                let mode = modes
                    .iter()
                    .find(|m| m.name == *name)
                    .unwrap_or_else(|| panic!("alias {alias}: no mode named {name} installed"));
                let def = mode.def.as_ref().unwrap_or_else(|| {
                    panic!("alias {alias}: mode {name} has no definition, so no provider ID")
                });
                callback_for.push(def.id.clone());
                alias_callback.insert(mode.name, parse(&format!("{alias}{CALLBACK_PATH}")));
            }
            alias_origins.push(AliasOrigin {
                origin: parse(alias),
                callback_for,
            });
        }
        let callbacks: BTreeMap<String, Url> = modes
            .iter()
            .map(|m| {
                let url = alias_callback
                    .get(m.name)
                    .cloned()
                    .unwrap_or_else(|| callback.clone());
                (m.name.to_owned(), url)
            })
            .collect();

        let clock = Arc::new(ManualClock::new(T0));
        let canaries = Canaries::new(seed);
        let vendor = FakeVendor::new(clock.clone(), canaries.clone());
        let secrets = Arc::new(MemSecrets::new());
        let mut config = ServiceConfig::new(public_origin, vec![parse(WEB_ORIGIN)]);
        config.alias_origins = alias_origins;

        let defs: Vec<ProviderDef> = modes.iter().filter_map(|m| m.def.clone()).collect();
        let mut installed = BTreeMap::new();
        for profile in modes::vendors(&modes) {
            let name = profile.name.clone();
            let mut held = modes
                .iter()
                .filter(|m| m.profile.name == name)
                .map(|m| &callbacks[m.name]);
            let redirect = held.next().unwrap_or(&callback).clone();
            assert!(
                held.all(|c| *c == redirect),
                "the modes vendor {name} plays need different callbacks"
            );
            installed.insert(name, vendor.install(profile, &redirect));
        }
        for mode in &modes {
            if let (Some(def), Some(owner)) = (&mode.def, modes::app_owner(mode, &defs))
                && owner == def.id
            {
                secrets.put(owner, installed[&mode.profile.name].clone());
            }
        }

        Env {
            seed,
            config,
            clock,
            ids: Arc::new(SeededIds::new(seed)),
            canaries,
            vendor,
            connections: Arc::new(MemConnectionRepo::new()),
            sessions: Arc::new(MemSessionRepo::new()),
            vault: Arc::new(FakeVault::new(seed)),
            secrets,
            clients: Arc::new(MemClientRegistry::new()),
            refresh_lock: Arc::new(MemRefreshLock::new()),
            events: Arc::new(RecordingEvents::new()),
            audit: Arc::new(RecordingAudit::new()),
            tokens: Arc::new(TestMacroTokens::seeded(seed)),
            modes,
            callback,
            callbacks,
            installed,
        }
    }

    /// The installed modes' definitions, as their files say (aliases
    /// unresolved): what the implementation's catalog gets.
    pub fn defs(&self) -> Vec<ProviderDef> {
        self.modes.iter().filter_map(|m| m.def.clone()).collect()
    }

    /// Every outbound port the service needs, on this environment's fakes
    /// (`http` is the vendor).
    pub fn ports(&self) -> Ports {
        Ports {
            http: Arc::new(self.vendor.clone()),
            connections: self.connections.clone(),
            sessions: self.sessions.clone(),
            vault: self.vault.clone(),
            secrets: self.secrets.clone(),
            clients: self.clients.clone(),
            refresh_lock: self.refresh_lock.clone(),
            events: self.events.clone(),
            audit: self.audit.clone(),
            clock: self.clock.clone(),
            ids: self.ids.clone(),
        }
    }

    /// What the catalog reads, on this environment's fakes.
    pub fn catalog_env(&self) -> CatalogEnv {
        CatalogEnv {
            secrets: self.secrets.clone(),
            clients: self.clients.clone(),
            clock: self.clock.clone(),
            public_origin: self.config.public_origin.clone(),
        }
    }

    /// Every public origin the deployment answers on: its own, then each
    /// alias.
    pub fn served_origins(&self) -> Vec<Url> {
        std::iter::once(self.config.public_origin.clone())
            .chain(self.config.alias_origins.iter().map(|a| a.origin.clone()))
            .collect()
    }

    /// The Macro user `<name>@example.com`.
    pub fn user(name: &str) -> MacroUserId {
        macro_user_id::user_id::MacroUserIdStr::try_from_email(&format!("{name}@example.com"))
            .unwrap_or_else(|e| panic!("{name}@example.com is not a Macro user ID: {e:?}"))
    }

    /// What Macro's web app passes to `begin`: the provider's default scopes,
    /// back to [`WEB_CALLBACK`].
    pub fn options(&self) -> ConnectOptions {
        ConnectOptions {
            scopes: Vec::new(),
            callback_url: parse(WEB_CALLBACK),
        }
    }

    /// The service's CIMD client ID: `{origin}/v1/oauth/client-metadata.json`.
    pub fn client_metadata_url(&self) -> Url {
        let origin = self.callback.as_str().trim_end_matches(CALLBACK_PATH);
        parse(&format!("{origin}{CLIENT_METADATA_PATH}"))
    }

    /// The installed mode named `name`.
    pub fn mode(&self, name: &str) -> &Mode {
        self.modes
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("no mode named {name} in this world"))
    }

    /// The stored row of connection `id`, whoever owns it.
    pub fn stored(&self, id: &ConnectionId) -> StoredConnection {
        self.connections
            .rows()
            .into_iter()
            .find(|r| &r.connection.id == id)
            .unwrap_or_else(|| panic!("no stored row for {id:?}"))
    }

    /// Whether a row for connection `id` is stored.
    pub fn is_stored(&self, id: &ConnectionId) -> bool {
        self.connections
            .rows()
            .iter()
            .any(|r| &r.connection.id == id)
    }
}

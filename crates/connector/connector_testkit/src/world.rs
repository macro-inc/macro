//! A `ConnectorService` on in-memory adapters, a `FakeVendor` and a manual clock.
//!
//! [`World::new`] wires everything; the submodules add what the service
//! suites share: driving connect flows ([`flow`]), proxied calls ([`call`]),
//! canary scans ([`leaks`]), grants made the way the old service made them
//! ([`legacy`]), what each auth mode can do ([`caps`]) and the journey every
//! mode runs ([`journey`]).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use connector_core::catalog::{CatalogEnv, DefinitionCatalog};
use connector_core::model::{
    ConnectOptions, ConnectionId, MacroUserId, ProviderId, ProviderSecrets, StoredConnection,
};
use connector_core::ports::inbound::HostedFlow;
use connector_core::provider_def::ProviderDef;
use connector_core::service::{AliasOrigin, ConnectorService, Ports, ServiceConfig};
use url::Url;

use crate::adapters::{
    FakeVault, MemClientRegistry, MemConnectionRepo, MemRefreshLock, MemSecrets, MemSessionRepo,
    RecordingAudit, RecordingEvents, TestMacroTokens,
};
use crate::browser::Browser;
use crate::canary::Canaries;
use crate::clock::{ManualClock, T0};
use crate::ids::SeededIds;
use crate::modes::{self, Mode};
use crate::vendor::FakeVendor;

pub mod call;
pub mod caps;
pub mod flow;
pub mod journey;
pub mod leaks;
pub mod legacy;

/// Production's public origin.
pub const PROD_ORIGIN: &str = "https://connect.macro.com";
/// Dev's public origin.
pub const DEV_ORIGIN: &str = "https://connect.dev.macro.com";
/// Dev's legacy alias, still the callback some vendors hold.
pub const LEGACY_DEV_ORIGIN: &str = "https://connect-dev.macro.com";
/// Every public origin the URL goldens cover.
pub const ORIGINS: [&str; 3] = [PROD_ORIGIN, DEV_ORIGIN, LEGACY_DEV_ORIGIN];

/// The service's OAuth callback path, under its public origin.
pub const CALLBACK_PATH: &str = "/v1/oauth/callback";
/// The Client ID Metadata Document's path, under the public origin. Its URL
/// is the service's client ID at every CIMD authorization server.
pub const CLIENT_METADATA_PATH: &str = "/v1/oauth/client-metadata.json";
/// Where partitioned clients' metadata documents live, under the public
/// origin: `{this}/{partition}/client-metadata.json`.
pub const CLIENT_PARTITIONS_PATH: &str = "/v1/oauth/clients";

/// Macro's web app: the only origin `ConnectOptions::callback_url` may use.
pub const WEB_ORIGIN: &str = "https://macro.com";
/// Where Macro's web app wants the browser back when a flow ends.
pub const WEB_CALLBACK: &str = "https://macro.com/app/connections/done";

/// Everything a service test needs, seeded: the service and every adapter
/// behind it, kept for inspection.
pub struct World {
    /// The seed everything random came from.
    pub seed: u64,
    /// The service's settings.
    pub config: ServiceConfig,
    /// Time.
    pub clock: Arc<ManualClock>,
    /// Randomness.
    pub ids: Arc<SeededIds>,
    /// Every fake secret.
    pub canaries: Canaries,
    /// Every vendor.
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
    /// Macro login tokens (for edge-shaped tests).
    pub tokens: Arc<TestMacroTokens>,
    /// The service under test.
    pub service: Arc<ConnectorService>,
    /// The catalog the service runs on, for `DefinitionCatalog::check`.
    pub catalog: Arc<DefinitionCatalog>,
    /// The installed modes, in the order given.
    pub modes: Vec<Mode>,
    /// The service's OAuth callback, `{origin}/v1/oauth/callback`, built
    /// here from the origin string: every vendor holds it byte for byte,
    /// except the vendors of modes an alias holds the callback for.
    pub callback: Url,
    /// The callback each installed mode's vendor holds, by mode name:
    /// `{alias}/v1/oauth/callback` for the modes an alias origin is the
    /// callback for (see [`World::with_aliases`]), else [`World::callback`].
    pub callbacks: BTreeMap<String, Url>,
    /// What each vendor's install returned, by vendor name. Modes sharing
    /// a vendor (an alias sharing its parent's OAuth app) share one install.
    pub installed: BTreeMap<String, ProviderSecrets>,
    /// Text of everything that left the core through this world's helpers,
    /// for [`World::assert_no_canary_leaked`].
    exits: Mutex<Vec<String>>,
}

impl World {
    /// A world on `origin` at `T0`, seeded with `seed`, with `modes`
    /// installed: definitions in the catalog (as their files say, aliases
    /// unresolved), profiles in the vendor (one vendor per profile name,
    /// serving every API of the modes it plays; see [`modes::vendors`]),
    /// and provider secrets in `secrets` under the ID of the provider
    /// whose OAuth app they are ([`modes::app_owner`]): an alias that
    /// inherits its `connect` gets none of its own, so the catalog must
    /// reach its parent's app through the alias. Panics if an alias's
    /// parent isn't installed too.
    pub fn new(seed: u64, origin: &str, modes: Vec<Mode>) -> World {
        World::with_aliases(seed, origin, &[], modes)
    }

    /// [`World::new`] for a deployment that also answers on other public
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
    ) -> World {
        let origin = origin.trim_end_matches('/');
        let public_origin = parse(origin);
        let callback = parse(&format!("{origin}{CALLBACK_PATH}"));
        let mut metadata_urls = vec![format!("{origin}{CLIENT_METADATA_PATH}")];

        let mut alias_origins = Vec::new();
        let mut alias_callback: BTreeMap<&str, Url> = BTreeMap::new();
        for (alias, names) in aliases {
            let alias = alias.trim_end_matches('/');
            metadata_urls.push(format!("{alias}{CLIENT_METADATA_PATH}"));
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
        let ids = Arc::new(SeededIds::new(seed));
        let canaries = Canaries::new(seed);
        let vault = Arc::new(FakeVault::new(seed));
        let vendor = FakeVendor::new(clock.clone(), canaries.clone());
        let connections = Arc::new(MemConnectionRepo::new());
        let sessions = Arc::new(MemSessionRepo::new());
        let secrets = Arc::new(MemSecrets::new());
        let clients = Arc::new(MemClientRegistry::new());
        let refresh_lock = Arc::new(MemRefreshLock::new());
        let events = Arc::new(RecordingEvents::new());
        let audit = Arc::new(RecordingAudit::new());
        let tokens = Arc::new(TestMacroTokens::seeded(seed));
        let mut config = ServiceConfig::new(public_origin.clone(), vec![parse(WEB_ORIGIN)]);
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

        let catalog = Arc::new(DefinitionCatalog::new(
            defs,
            CatalogEnv {
                secrets: secrets.clone(),
                clients: clients.clone(),
                clock: clock.clone(),
                public_origin,
            },
        ));
        let ports = Ports {
            http: Arc::new(vendor.clone()),
            connections: connections.clone(),
            sessions: sessions.clone(),
            vault: vault.clone(),
            secrets: secrets.clone(),
            clients: clients.clone(),
            refresh_lock: refresh_lock.clone(),
            events: events.clone(),
            audit: audit.clone(),
            clock: clock.clone(),
            ids: ids.clone(),
        };
        let service = Arc::new(ConnectorService::new(
            ports,
            catalog.clone(),
            config.clone(),
        ));

        // Authorization servers fetch the service's own document, as they
        // would over the internet. Weak: the vendor is inside the service.
        let weak = Arc::downgrade(&service);
        // A partitioned client's document is at
        // `{origin}/v1/oauth/clients/{partition}/client-metadata.json`.
        vendor.set_client_metadata(Arc::new(move |url: &Url| {
            let partition = if metadata_urls.iter().any(|m| m == url.as_str()) {
                None
            } else {
                let served = metadata_urls.iter().any(|m| {
                    m.strip_suffix(CLIENT_METADATA_PATH)
                        .is_some_and(|origin| url.as_str().starts_with(origin))
                });
                let p = url
                    .path()
                    .strip_prefix(CLIENT_PARTITIONS_PATH)?
                    .strip_prefix('/')?
                    .strip_suffix("/client-metadata.json")?;
                if !served || url.query().is_some() || p.contains('/') {
                    return None;
                }
                Some(p.to_owned())
            };
            let host = url.host_str()?;
            weak.upgrade()
                .and_then(|s| s.client_metadata_document(host, partition.as_deref()).ok())
        }));

        World {
            seed,
            config,
            clock,
            ids,
            canaries,
            vendor,
            connections,
            sessions,
            vault,
            secrets,
            clients,
            refresh_lock,
            events,
            audit,
            tokens,
            service,
            catalog,
            modes,
            callback,
            callbacks,
            installed,
            exits: Mutex::new(Vec::new()),
        }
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

    /// A browser on this world's hosted page and vendors.
    pub fn browser(&self) -> Browser {
        let flow: Arc<dyn HostedFlow> = self.service.clone();
        Browser::new(flow, self.vendor.clone(), self.config.public_origin.clone())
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

/// Parses a URL the testkit wrote itself.
pub fn parse(url: &str) -> Url {
    Url::parse(url).unwrap_or_else(|e| panic!("{url} is not a URL: {e}"))
}

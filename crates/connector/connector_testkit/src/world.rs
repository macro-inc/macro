//! The test environment, the implementations under test, and [`World`]:
//! one implementation built on one environment.
//!
//! [`Env`] is everything a service suite runs against except the service:
//! a manual clock, seeded ids, canaries, a [`FakeVendor`](crate::FakeVendor), an in-memory
//! adapter for every outbound port, the config, the installed modes and
//! their provider secrets. An [`Implementation`] builds the inbound ports
//! ([`Inbound`]) on an `Env`; [`InProcess`] is `ConnectorService` itself,
//! and other crates plug in theirs (the HTTP edge over its routers). The
//! suites in [`crate::suites`] see only the five inbound traits and what
//! the environment's fakes observed.
//!
//! The submodules add what the suites share: driving connect flows
//! ([`flow`]), proxied calls ([`call`]), canary scans ([`leaks`]), grants
//! made the way the old service made them ([`legacy`]), what each auth mode
//! can do ([`caps`]) and the journey every mode runs ([`journey`]).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use connector_core::model::MacroUserId;
use url::Url;

use crate::browser::Browser;
use crate::modes::Mode;

pub mod call;
pub mod caps;
mod env;
pub mod flow;
mod implementation;
pub mod journey;
pub mod leaks;
pub mod legacy;

pub use env::Env;
pub use implementation::{ClientMetadata, Implementation, InProcess, Inbound};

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

/// One implementation of the inbound ports, built on one [`Env`], for a
/// suite to drive. Derefs to the environment, so `world.vendor`,
/// `world.events` and the rest read the fakes directly.
pub struct World {
    /// Everything but the service.
    pub env: Env,
    /// The implementation under test, as its inbound ports.
    pub service: Inbound,
    /// Text of everything that left the core through this world's helpers,
    /// for [`World::assert_no_canary_leaked`].
    exits: Mutex<Vec<String>>,
}

impl std::ops::Deref for World {
    type Target = Env;

    fn deref(&self) -> &Env {
        &self.env
    }
}

impl World {
    /// `imp` built on [`Env::new`]`(seed, origin, modes)`.
    pub async fn new(imp: &dyn Implementation, seed: u64, origin: &str, modes: Vec<Mode>) -> World {
        World::build(imp, Env::new(seed, origin, modes)).await
    }

    /// `imp` built on [`Env::with_aliases`].
    pub async fn with_aliases(
        imp: &dyn Implementation,
        seed: u64,
        origin: &str,
        aliases: &[(&str, &[&str])],
        modes: Vec<Mode>,
    ) -> World {
        World::build(imp, Env::with_aliases(seed, origin, aliases, modes)).await
    }

    /// `imp` built on `env`. Authorization servers fetch the service's
    /// Client ID Metadata Documents as they would over the internet; the
    /// vendor's fetch is synchronous, so every document the deployment
    /// serves (each public host, unpartitioned and each of
    /// `ServiceConfig::cimd_partitions`) is asked of the implementation
    /// here, through [`ClientMetadata`], and the vendor answers from those.
    pub async fn build(imp: &dyn Implementation, env: Env) -> World {
        let service = imp.build(&env).await;
        let mut documents: BTreeMap<String, Bytes> = BTreeMap::new();
        for origin in env.served_origins() {
            let Some(host) = origin.host_str() else {
                continue;
            };
            let origin = origin.as_str().trim_end_matches('/');
            let partitions = std::iter::once(None)
                .chain(env.config.cimd_partitions.iter().map(|p| Some(p.as_str())));
            for partition in partitions {
                let url = match partition {
                    None => format!("{origin}{CLIENT_METADATA_PATH}"),
                    Some(p) => format!("{origin}{CLIENT_PARTITIONS_PATH}/{p}/client-metadata.json"),
                };
                if let Ok(doc) = service.metadata.document(host, partition).await {
                    documents.insert(url, doc);
                }
            }
        }
        env.vendor.set_client_metadata(Arc::new(move |url: &Url| {
            documents.get(url.as_str()).cloned()
        }));
        World {
            env,
            service,
            exits: Mutex::new(Vec::new()),
        }
    }

    /// The Macro user `<name>@example.com`.
    pub fn user(name: &str) -> MacroUserId {
        Env::user(name)
    }

    /// A browser on this world's hosted page and vendors.
    pub fn browser(&self) -> Browser {
        Browser::new(
            self.service.hosted.clone(),
            self.vendor.clone(),
            self.config.public_origin.clone(),
        )
    }
}

/// Parses a URL the testkit wrote itself.
pub fn parse(url: &str) -> Url {
    Url::parse(url).unwrap_or_else(|e| panic!("{url} is not a URL: {e}"))
}

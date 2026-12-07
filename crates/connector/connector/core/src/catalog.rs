//! Builds provider specs: from definitions for catalog apps, from discovery for
//! MCP servers named by URL.
//!
//! A `ProviderDef` is data. This module holds one shared implementation of
//! each spec part, a hook registry for the few providers that break a
//! standard, and the builder that puts them together. The builder is also the
//! validator: it checks the whole definition, with its secrets and hooks,
//! before it builds anything, and reports every problem at once.
//!
//! - `template`: `{placeholder}` URLs, hosts and paths, and the strict patterns
//!   every placeholder value must match.
//! - `call`: the host lock (`Endpoints`), the signers, the standard `Classify`.
//! - `oauth`: the token endpoint, the refresh-token and client-credentials
//!   refreshers, the RFC 7009 revoker.
//! - `connect`: the OAuth code, app install and form `ConnectMethod`s.
//! - `github`: GitHub App installation tokens, minted with a JWT.
//! - `identify`: `Identify` by JSON pointers.
//! - `sigv4`: AWS SigV4 signing.
//! - `hooks`: the hook registry and the built-in hooks.
//! - `alias`: filling an alias's sections from its parent.
//! - `build`: validation and the builder.

mod alias;
mod build;
mod call;
mod connect;
mod github;
mod hooks;
mod identify;
mod oauth;
mod sigv4;
mod template;
#[cfg(test)]
mod test;

use crate::mcp::Mcp;
pub use build::ApiParts;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use serde_json::Value;
use url::Url;

use crate::model::{
    ConnectTarget, ConnectionConfig, Error, Provider, ProviderId, ProviderSecrets, Result,
};
use crate::ports::outbound::{ClientRegistry, Clock, Secrets};
use crate::provider::{Catalog, ProviderSpec};
use crate::provider_def::{ConnectDef, ProviderDef};
use build::{Inputs, Problem, Problems};
use hooks::Hooks;

/// A built spec is reused this long, then built again from fresh provider
/// secrets, so a rotated client secret is picked up without a restart.
const SPEC_TTL_SECS: u64 = 300;

/// What the catalog needs beyond the definitions.
#[derive(Clone)]
pub struct CatalogEnv {
    /// Each provider's clients and keys, read when its spec is built.
    pub secrets: Arc<dyn Secrets>,
    /// Clients registered at MCP authorization servers (DCR).
    pub clients: Arc<dyn ClientRegistry>,
    pub clock: Arc<dyn Clock>,
    /// The service's public origin. The OAuth callback
    /// (`/v1/oauth/callback`) and the CIMD client ID
    /// (`/v1/oauth/client-metadata.json`) derive from it.
    pub public_origin: Url,
}

/// The catalog the service runs on: one spec per definition, plus MCP servers
/// discovered by URL.
pub struct DefinitionCatalog {
    defs: Vec<ProviderDef>,
    env: CatalogEnv,
    hooks: Hooks,
    mcp: Result<Mcp>,
    built: Mutex<BTreeMap<ProviderId, (u64, Arc<ProviderSpec>)>>,
}

impl DefinitionCatalog {
    /// Keeps the definitions; nothing is checked or built yet.
    pub fn new(defs: Vec<ProviderDef>, env: CatalogEnv) -> Self {
        let mcp = Mcp::new(&env);
        DefinitionCatalog {
            defs,
            env,
            hooks: Hooks::builtin(),
            mcp,
            built: Mutex::new(BTreeMap::new()),
        }
    }

    /// Checks every definition with its secrets and hooks, and reports every
    /// problem at once (`Invalid`, one `provider: where: problem` per line).
    /// The service runs it at startup, so a bad definition stops a deploy
    /// instead of failing a user's call.
    #[tracing::instrument(skip_all, fields(definitions = self.defs.len()))]
    pub async fn check(&self) -> Result<()> {
        let mut problems: Vec<Problem> = Vec::new();
        if let Err(err) = &self.mcp {
            problems.push(Problem {
                provider: "mcp".into(),
                at: "catalog".into(),
                problem: format!("MCP could not start: {err}"),
            });
        }
        let mut seen = BTreeSet::new();
        for def in &self.defs {
            if !seen.insert(&def.id) {
                problems.push(Problem {
                    provider: def.id.0.clone(),
                    at: "id".into(),
                    problem: "defined twice".into(),
                });
                continue;
            }
            match self.check_one(def).await {
                Ok(()) => {}
                Err(mut list) => problems.append(&mut list),
            }
        }
        if problems.is_empty() {
            return Ok(());
        }
        tracing::error!(
            problems = problems.len(),
            "provider definitions failed the check"
        );
        Err(Error::Invalid(
            problems
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        ))
    }

    async fn check_one(&self, def: &ProviderDef) -> std::result::Result<(), Vec<Problem>> {
        let resolved = alias::resolve(def, &self.defs)?;
        let secrets = self.secrets_of(&resolved.app_owner).await.map_err(|err| {
            vec![Problem {
                provider: def.id.0.clone(),
                at: "secrets".into(),
                problem: format!(
                    "could not load the secrets of {}: {err}",
                    resolved.app_owner.0
                ),
            }]
        })?;
        let inp = self.inputs(&secrets);
        if matches!(resolved.def.connect, Some(ConnectDef::McpOauth { .. })) {
            let mut e = Problems::new(&def.id.0);
            build::check_mcp_connect(&resolved.def, &mut e);
            let mut list = e.list;
            if let Err(mut more) = build::build_api(&resolved.def, &inp) {
                list.append(&mut more);
            }
            if let Ok(mcp) = &self.mcp
                && let Err(err) = mcp.for_def(&resolved.def)
            {
                list.push(Problem {
                    provider: def.id.0.clone(),
                    at: "connect".into(),
                    problem: format!("MCP refused it: {err}"),
                });
            }
            return if list.is_empty() { Ok(()) } else { Err(list) };
        }
        build::build(&resolved.def, &inp).map(|_| ())
    }

    fn inputs<'a>(&'a self, secrets: &'a ProviderSecrets) -> Inputs<'a> {
        Inputs {
            secrets,
            hooks: &self.hooks,
            clock: &self.env.clock,
        }
    }

    /// A provider's secrets; none stored is no secrets, so the check names
    /// each missing one.
    async fn secrets_of(&self, id: &ProviderId) -> Result<ProviderSecrets> {
        match self.env.secrets.provider(id).await {
            Err(Error::NotFound) => Ok(ProviderSecrets::default()),
            other => other,
        }
    }

    fn mcp(&self) -> Result<&Mcp> {
        self.mcp.as_ref().map_err(Clone::clone)
    }

    /// The spec for the definition `id`, built from its definition and its
    /// app owner's secrets, or reused if built recently.
    async fn spec(&self, id: &ProviderId) -> Result<Arc<ProviderSpec>> {
        let now = self.env.clock.now();
        if let Some((at, spec)) = self
            .built
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            && now.saturating_sub(*at) < SPEC_TTL_SECS
        {
            return Ok(spec.clone());
        }
        let def = self
            .defs
            .iter()
            .find(|d| &d.id == id)
            .ok_or(Error::NotFound)?;
        let resolved = alias::resolve(def, &self.defs).map_err(refused)?;
        let secrets = self.secrets_of(&resolved.app_owner).await?;
        let inp = self.inputs(&secrets);
        let spec = if matches!(resolved.def.connect, Some(ConnectDef::McpOauth { .. })) {
            let api = build::build_api(&resolved.def, &inp).map_err(refused)?;
            let mut spec = self.mcp()?.for_def(&resolved.def)?;
            spec.info = api.info;
            spec.endpoints = api.endpoints;
            spec.signer = api.signer;
            spec.classify = api.classify;
            if let Some(revoker) = api.revoker {
                spec.revoker = Some(revoker);
            }
            spec
        } else {
            build::build(&resolved.def, &inp).map_err(refused)?
        };
        let spec = Arc::new(spec);
        self.built
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.clone(), (now, spec.clone()));
        Ok(spec)
    }
}

/// A definition that fails to build, at use: the check should have caught it.
fn refused(problems: Vec<Problem>) -> Error {
    tracing::error!(
        problems = problems.len(),
        "a provider definition failed to build"
    );
    Error::Invalid(
        problems
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

#[async_trait]
impl Catalog for DefinitionCatalog {
    async fn list(&self) -> Result<Vec<Provider>> {
        Ok(self
            .defs
            .iter()
            .filter_map(|d| alias::resolve(d, &self.defs).ok())
            .map(|r| build::info(&r.def))
            .collect())
    }

    async fn get(&self, id: &ProviderId, config: &ConnectionConfig) -> Result<Arc<ProviderSpec>> {
        if let Ok(mcp) = &self.mcp
            && let Some(spec) = mcp.for_stored(id, config)
        {
            return spec;
        }
        self.spec(id).await
    }

    async fn for_target(&self, target: &ConnectTarget) -> Result<(ProviderId, Arc<ProviderSpec>)> {
        match target {
            ConnectTarget::Provider(id) => Ok((id.clone(), self.spec(id).await?)),
            ConnectTarget::McpServer(url) => self.mcp()?.for_server(url),
        }
    }
}

// ---------- Small helpers shared by the parts ----------

/// Compares secrets without leaking where they differ.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// A JSON string or number, as a string: account IDs come as either.
pub(crate) fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub(crate) fn invalid(msg: impl Into<String>) -> Error {
    Error::Invalid(msg.into())
}

/// A value from a connection's config or a flow's values, by name.
pub(crate) fn value<'a>(values: &'a BTreeMap<String, String>, name: &str) -> Result<&'a str> {
    values
        .get(name)
        .map(String::as_str)
        .ok_or_else(|| invalid(format!("the connection has no `{name}`")))
}

// ---------- Time, without a date crate ----------

/// Days since 1970-01-01 for a civil date (proleptic Gregorian).
pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// (year, month, day, hour, minute, second) for Unix seconds.
pub(crate) fn civil(secs: u64) -> (i64, i64, i64, u64, u64, u64) {
    let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX / 2);
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Unix seconds for `2026-01-02T03:04:05Z` (UTC only, as GitHub sends it).
pub(crate) fn parse_utc(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    let at = |i: usize| b.get(i).copied();
    if b.len() != 20
        || at(4) != Some(b'-')
        || at(7) != Some(b'-')
        || at(10) != Some(b'T')
        || at(13) != Some(b':')
        || at(16) != Some(b':')
        || at(19) != Some(b'Z')
    {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let days = days_from_civil(n(0..4)?, n(5..7)?, n(8..10)?);
    let secs = days * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?;
    u64::try_from(secs).ok()
}

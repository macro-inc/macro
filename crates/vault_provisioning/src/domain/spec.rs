//! The team vault spec, shared with the Python operator tools through
//! `infra/openbao/team_vault_spec.json`, which also renders the provisioner's
//! pinned policy. Edit that file only together with a `bootstrap_root` run.
use super::models::{JwtRole, KvConfig, TeamId};
use serde::Deserialize;
use std::{collections::BTreeMap, time::Duration};

const EMBEDDED: &str = include_str!("../../../../infra/openbao/team_vault_spec.json");

/// Everything a team vault holds that does not depend on deployment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamVaultSpec {
    /// `passwords/config`.
    pub kv_config: KvConfig,
    /// `passwords-service` policy text.
    pub service_policy: String,
    service_role: JwtRole,
    lifecycle_role: JwtRole,
}

/// The spec file does not have the expected shape.
#[derive(Debug, thiserror::Error)]
#[error("invalid team vault spec: {0}")]
pub struct SpecError(String);

impl TeamVaultSpec {
    /// The spec compiled into this binary.
    pub fn embedded() -> Result<Self, SpecError> {
        Self::parse(EMBEDDED)
    }

    /// Parse a spec document.
    pub fn parse(text: &str) -> Result<Self, SpecError> {
        let document: SpecDocument =
            serde_json::from_str(text).map_err(|error| SpecError(error.to_string()))?;
        Ok(Self {
            kv_config: KvConfig {
                max_versions: number(&document.kv_config.max_versions)?,
                cas_required: document.kv_config.cas_required,
            },
            service_policy: document.service_policy,
            service_role: document.service_role.try_into()?,
            lifecycle_role: document.lifecycle_role.try_into()?,
        })
    }

    /// The team's `passwords-service` role.
    pub fn service_role(&self, team: TeamId) -> JwtRole {
        bound_to(&self.service_role, team)
    }

    /// The team's root lifecycle role.
    pub fn lifecycle_role(&self, team: TeamId) -> JwtRole {
        bound_to(&self.lifecycle_role, team)
    }
}

fn bound_to(role: &JwtRole, team: TeamId) -> JwtRole {
    JwtRole {
        bound_claims: [("team_id".to_owned(), team.0.to_string())].into(),
        ..role.clone()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpecDocument {
    kv_config: KvConfigDocument,
    service_policy: String,
    service_role: RoleDocument,
    lifecycle_role: RoleDocument,
}

// Numbers are strings in the spec, as they are on the wire to OpenBao.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KvConfigDocument {
    max_versions: String,
    cas_required: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoleDocument {
    role_type: String,
    user_claim: String,
    bound_subject: String,
    bound_audiences: Vec<String>,
    claim_mappings: BTreeMap<String, String>,
    clock_skew_leeway: String,
    expiration_leeway: String,
    not_before_leeway: String,
    token_policies: Vec<String>,
    token_no_default_policy: bool,
    token_ttl: String,
    token_max_ttl: String,
    token_explicit_max_ttl: String,
}

impl TryFrom<RoleDocument> for JwtRole {
    type Error = SpecError;

    fn try_from(role: RoleDocument) -> Result<Self, SpecError> {
        Ok(JwtRole {
            role_type: role.role_type,
            user_claim: role.user_claim,
            bound_subject: role.bound_subject,
            bound_audiences: role.bound_audiences,
            bound_claims: BTreeMap::new(),
            claim_mappings: role.claim_mappings,
            clock_skew_leeway: number(&role.clock_skew_leeway)?,
            expiration_leeway: number(&role.expiration_leeway)?,
            not_before_leeway: number(&role.not_before_leeway)?,
            token_policies: role.token_policies,
            token_no_default_policy: role.token_no_default_policy,
            token_ttl: seconds(&role.token_ttl)?,
            token_max_ttl: seconds(&role.token_max_ttl)?,
            token_explicit_max_ttl: seconds(&role.token_explicit_max_ttl)?,
        })
    }
}

fn number<Number: std::str::FromStr>(text: &str) -> Result<Number, SpecError> {
    text.parse()
        .map_err(|_| SpecError(format!("{text:?} is not a number")))
}

/// `"60s"`: the only duration form the provisioner policy pins.
fn seconds(text: &str) -> Result<Duration, SpecError> {
    let digits = text
        .strip_suffix('s')
        .ok_or_else(|| SpecError(format!("{text:?} is not whole seconds")))?;
    number(digits).map(Duration::from_secs)
}

#[cfg(test)]
mod test;

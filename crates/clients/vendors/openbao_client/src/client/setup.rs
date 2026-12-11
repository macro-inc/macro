//! Team vault setup for the scoped provisioner: create-only writes and the reads
//! that verify an existing piece. Policy (what a piece must look like) belongs
//! to the caller.
//!
//! OpenBao 2.7.2 policy `allowed_parameters` never match JSON numbers, so writes
//! send numbers and durations as strings (`"100"`, `"-1"`, `"60s"`); reads
//! return them as numbers, durations in seconds.
use super::{OpenBaoClient, Session};
use crate::{
    Cause, Error, SecretString,
    error::Operation,
    generated::{self, types},
};
use std::collections::BTreeMap;

/// A secrets engine or auth method mount.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    /// Plugin type, such as `kv`, `totp` or `jwt`.
    pub kind: String,
    /// Mount options; empty when OpenBao reports none.
    pub options: BTreeMap<String, String>,
}

/// A namespace as its parent sees it.
#[derive(Clone, Copy, Debug)]
pub struct Namespace {
    /// Mid-creation or mid-deletion.
    pub tainted: bool,
}

/// KV v2 engine configuration. Unconfigured reads `max_versions=0`, `cas_required=false`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KvConfig {
    /// Versions retained per key.
    pub max_versions: u64,
    /// Whether every write needs a check-and-set version.
    pub cas_required: bool,
}

/// JWT auth configuration with static validation keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JwtConfig {
    /// PEM public keys, as stored (OpenBao drops the trailing newline).
    pub validation_keys: Vec<String>,
    /// Required `iss` claim.
    pub issuer: String,
    /// Accepted signing algorithms.
    pub algorithms: Vec<String>,
}

/// A JWT configuration as read back.
#[derive(Clone, Debug)]
pub struct JwtConfigReading {
    /// The static key configuration.
    pub config: JwtConfig,
    /// OIDC discovery, a JWKS URL or provider configuration is also set.
    pub remote_keys: bool,
}

/// A JWT role's settings that setup writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JwtRole {
    /// Always `jwt`.
    pub role_type: String,
    /// Claim naming the entity alias.
    pub user_claim: String,
    /// Required `sub` claim.
    pub bound_subject: String,
    /// Accepted `aud` claims.
    pub bound_audiences: Vec<String>,
    /// Required claim values. A non-string value read back is its JSON text.
    pub bound_claims: BTreeMap<String, String>,
    /// Claims copied into token metadata.
    pub claim_mappings: BTreeMap<String, String>,
    /// Seconds; -1 disables leeway.
    pub clock_skew_leeway: i64,
    /// Seconds; -1 disables leeway.
    pub expiration_leeway: i64,
    /// Seconds; -1 disables leeway.
    pub not_before_leeway: i64,
    /// Policies attached to issued tokens.
    pub token_policies: Vec<String>,
    /// Whether issued tokens omit the `default` policy.
    pub token_no_default_policy: bool,
    /// Seconds.
    pub token_ttl: i64,
    /// Seconds.
    pub token_max_ttl: i64,
    /// Seconds.
    pub token_explicit_max_ttl: i64,
}

/// A JWT role as read back.
#[derive(Clone, Debug)]
pub struct JwtRoleReading {
    /// The settings setup writes.
    pub role: JwtRole,
    /// A token period, use limit or bound CIDRs is also set.
    pub token_limits: bool,
}

impl From<types::MountInfo> for Mount {
    fn from(mount: types::MountInfo) -> Self {
        Self {
            kind: mount.type_,
            options: mount.options.unwrap_or_default(),
        }
    }
}

impl From<types::JwtRole> for JwtRoleReading {
    fn from(role: types::JwtRole) -> Self {
        let bound_claims = role
            .bound_claims
            .unwrap_or_default()
            .into_iter()
            .map(|(claim, value)| match value {
                serde_json::Value::String(value) => (claim, value),
                value => (claim, value.to_string()),
            })
            .collect();
        Self {
            token_limits: role.token_period.unwrap_or_default() != 0
                || role.token_num_uses.unwrap_or_default() != 0
                || !role.token_bound_cidrs.unwrap_or_default().is_empty(),
            role: JwtRole {
                role_type: role.role_type.unwrap_or_default(),
                user_claim: role.user_claim.unwrap_or_default(),
                bound_subject: role.bound_subject.unwrap_or_default(),
                bound_audiences: role.bound_audiences.unwrap_or_default(),
                bound_claims,
                claim_mappings: role.claim_mappings.unwrap_or_default(),
                clock_skew_leeway: role.clock_skew_leeway.unwrap_or_default(),
                expiration_leeway: role.expiration_leeway.unwrap_or_default(),
                not_before_leeway: role.not_before_leeway.unwrap_or_default(),
                token_policies: role.token_policies.unwrap_or_default(),
                token_no_default_policy: role.token_no_default_policy.unwrap_or_default(),
                token_ttl: role.token_ttl.unwrap_or_default(),
                token_max_ttl: role.token_max_ttl.unwrap_or_default(),
                token_explicit_max_ttl: role.token_explicit_max_ttl.unwrap_or_default(),
            },
        }
    }
}

impl From<&JwtRole> for types::JwtRoleRequest {
    fn from(role: &JwtRole) -> Self {
        Self {
            role_type: role.role_type.clone(),
            user_claim: role.user_claim.clone(),
            bound_subject: role.bound_subject.clone(),
            bound_audiences: role.bound_audiences.clone(),
            bound_claims: role.bound_claims.clone(),
            claim_mappings: role.claim_mappings.clone(),
            clock_skew_leeway: role.clock_skew_leeway.to_string(),
            expiration_leeway: role.expiration_leeway.to_string(),
            not_before_leeway: role.not_before_leeway.to_string(),
            token_policies: role.token_policies.clone(),
            token_no_default_policy: role.token_no_default_policy,
            token_ttl: format!("{}s", role.token_ttl),
            token_max_ttl: format!("{}s", role.token_max_ttl),
            token_explicit_max_ttl: format!("{}s", role.token_explicit_max_ttl),
        }
    }
}

/// A missing piece reads as `None`; every other failure stays an error.
fn missing_as_none<T>(
    result: Result<generated::ResponseValue<T>, generated::Error<types::ErrorResponse>>,
    operation: Operation<'_>,
) -> Result<Option<T>, Error> {
    match result.map_err(|error| Error::generated(error, operation)) {
        Ok(response) => Ok(Some(response.into_inner())),
        Err(error) if error.cause() == Cause::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

impl OpenBaoClient {
    /// Log in through the parent's `macro-provisioner` JWT mount.
    #[tracing::instrument(skip_all, err, name = "openbao.login_provisioner", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn login_provisioner(
        &self,
        role: &str,
        jwt: &SecretString,
        audit_id: Option<&str>,
    ) -> Result<Session, Error> {
        let body = types::LoginRequest {
            jwt: jwt.clone(),
            role: role.into(),
        };
        let response = self
            .api
            .login_provisioner(None, audit_id, &body)
            .await
            .map_err(|error| Error::generated(error, Operation::Login))?;
        let auth = response.into_inner().auth;
        Ok(Session {
            token: auth.client_token,
            namespace: None,
            lease: std::time::Duration::from_secs(auth.lease_duration),
        })
    }

    /// The parent's audit devices by path, each with its options.
    #[tracing::instrument(skip_all, err, name = "openbao.audit_devices", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn audit_devices(
        &self,
        session: &Session,
        audit_id: Option<&str>,
    ) -> Result<BTreeMap<String, BTreeMap<String, String>>, Error> {
        session.require_parent()?;
        let response = self
            .api
            .list_audit_devices(session.token.expose(), audit_id)
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(response
            .into_inner()
            .data
            .into_iter()
            .map(|(path, device)| (path, device.options.unwrap_or_default()))
            .collect())
    }

    /// A child namespace, or `None` when it does not exist.
    #[tracing::instrument(skip_all, err, name = "openbao.namespace", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn namespace(
        &self,
        session: &Session,
        path: &str,
        audit_id: Option<&str>,
    ) -> Result<Option<Namespace>, Error> {
        session.require_parent()?;
        match self
            .api
            .read_namespace(path, session.token.expose(), audit_id)
            .await
            .map_err(|error| Error::generated(error, Operation::Namespace))
        {
            Ok(response) => Ok(Some(Namespace {
                tainted: response.into_inner().data.tainted,
            })),
            Err(error) if error.cause() == Cause::Namespace => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Create a child namespace. OpenBao answers a POST to an existing one as an
    /// update; one mid-creation or mid-deletion is `Cause::NamespaceBusy`.
    #[tracing::instrument(skip_all, err, name = "openbao.create_namespace", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn create_namespace(
        &self,
        session: &Session,
        path: &str,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        session.require_parent()?;
        self.api
            .create_namespace(
                path,
                session.token.expose(),
                audit_id,
                &types::EmptyRequest {},
            )
            .await
            .map_err(|error| Error::generated(error, Operation::CreateNamespace))?;
        Ok(())
    }

    /// A role on the parent's `macro-lifecycle` JWT mount.
    #[tracing::instrument(skip_all, err, name = "openbao.lifecycle_role", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn lifecycle_role(
        &self,
        session: &Session,
        name: &str,
        audit_id: Option<&str>,
    ) -> Result<Option<JwtRoleReading>, Error> {
        session.require_parent()?;
        let found = missing_as_none(
            self.api
                .read_lifecycle_role(name, session.token.expose(), audit_id)
                .await,
            Operation::Other,
        )?;
        Ok(found.map(|response| response.data.into()))
    }

    /// Write a role on the parent's `macro-lifecycle` JWT mount.
    #[tracing::instrument(skip_all, err, name = "openbao.write_lifecycle_role", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn write_lifecycle_role(
        &self,
        session: &Session,
        name: &str,
        role: &JwtRole,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        session.require_parent()?;
        self.api
            .write_lifecycle_role(name, session.token.expose(), audit_id, &role.into())
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(())
    }

    /// Secrets engine mounts in `namespace`, by path (`passwords/`).
    #[tracing::instrument(skip_all, err, name = "openbao.mounts", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn mounts(
        &self,
        session: &Session,
        namespace: &str,
        audit_id: Option<&str>,
    ) -> Result<BTreeMap<String, Mount>, Error> {
        session.require_parent()?;
        let response = self
            .api
            .list_mounts(namespace, session.token.expose(), audit_id)
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(mounts(response.into_inner()))
    }

    /// Enable a secrets engine; an existing mount at `path` is `Cause::PathInUse`.
    #[tracing::instrument(skip_all, err, name = "openbao.enable_mount", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn enable_mount(
        &self,
        session: &Session,
        namespace: &str,
        path: &str,
        kind: &str,
        options: &BTreeMap<String, String>,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        session.require_parent()?;
        let body = types::EnableMountRequest {
            type_: kind.into(),
            options: options.clone(),
        };
        self.api
            .enable_mount(path, namespace, session.token.expose(), audit_id, &body)
            .await
            .map_err(|error| Error::generated(error, Operation::Enable))?;
        Ok(())
    }

    /// Auth method mounts in `namespace`, by path (`macro/`).
    #[tracing::instrument(skip_all, err, name = "openbao.auth_methods", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn auth_methods(
        &self,
        session: &Session,
        namespace: &str,
        audit_id: Option<&str>,
    ) -> Result<BTreeMap<String, Mount>, Error> {
        session.require_parent()?;
        let response = self
            .api
            .list_auth_methods(namespace, session.token.expose(), audit_id)
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(mounts(response.into_inner()))
    }

    /// Enable an auth method with no options; an existing one is `Cause::PathInUse`.
    #[tracing::instrument(skip_all, err, name = "openbao.enable_auth_method", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn enable_auth_method(
        &self,
        session: &Session,
        namespace: &str,
        path: &str,
        kind: &str,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        session.require_parent()?;
        let body = types::EnableAuthRequest { type_: kind.into() };
        self.api
            .enable_auth_method(path, namespace, session.token.expose(), audit_id, &body)
            .await
            .map_err(|error| Error::generated(error, Operation::Enable))?;
        Ok(())
    }

    /// The `passwords` KV v2 configuration in `namespace`.
    #[tracing::instrument(skip_all, err, name = "openbao.kv_config", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn kv_config(
        &self,
        session: &Session,
        namespace: &str,
        audit_id: Option<&str>,
    ) -> Result<Option<KvConfig>, Error> {
        session.require_parent()?;
        let found = missing_as_none(
            self.api
                .read_kv_config(namespace, session.token.expose(), audit_id)
                .await,
            Operation::Other,
        )?;
        Ok(found.map(|response| KvConfig {
            max_versions: response.data.max_versions,
            cas_required: response.data.cas_required,
        }))
    }

    /// Write the `passwords` KV v2 configuration in `namespace`.
    #[tracing::instrument(skip_all, err, name = "openbao.write_kv_config", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn write_kv_config(
        &self,
        session: &Session,
        namespace: &str,
        config: &KvConfig,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        session.require_parent()?;
        let body = types::KvConfigRequest {
            max_versions: config.max_versions.to_string(),
            cas_required: config.cas_required,
        };
        self.api
            .write_kv_config(namespace, session.token.expose(), audit_id, &body)
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(())
    }

    /// The `macro` JWT auth configuration in `namespace`.
    #[tracing::instrument(skip_all, err, name = "openbao.jwt_config", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn jwt_config(
        &self,
        session: &Session,
        namespace: &str,
        audit_id: Option<&str>,
    ) -> Result<Option<JwtConfigReading>, Error> {
        session.require_parent()?;
        let found = missing_as_none(
            self.api
                .read_jwt_config(namespace, session.token.expose(), audit_id)
                .await,
            Operation::Other,
        )?;
        Ok(found.map(|response| {
            let config = response.data;
            JwtConfigReading {
                remote_keys: !config.oidc_discovery_url.unwrap_or_default().is_empty()
                    || !config.jwks_url.unwrap_or_default().is_empty()
                    || !config.provider_config.unwrap_or_default().is_empty(),
                config: JwtConfig {
                    validation_keys: config.jwt_validation_pubkeys.unwrap_or_default(),
                    issuer: config.bound_issuer.unwrap_or_default(),
                    algorithms: config.jwt_supported_algs.unwrap_or_default(),
                },
            }
        }))
    }

    /// Write the `macro` JWT auth configuration in `namespace`.
    #[tracing::instrument(skip_all, err, name = "openbao.write_jwt_config", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn write_jwt_config(
        &self,
        session: &Session,
        namespace: &str,
        config: &JwtConfig,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        session.require_parent()?;
        let body = types::JwtConfigRequest {
            jwt_validation_pubkeys: config.validation_keys.clone(),
            bound_issuer: config.issuer.clone(),
            jwt_supported_algs: config.algorithms.clone(),
        };
        self.api
            .write_jwt_config(namespace, session.token.expose(), audit_id, &body)
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(())
    }

    /// An ACL policy's text in `namespace`.
    #[tracing::instrument(skip_all, err, name = "openbao.policy", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn policy(
        &self,
        session: &Session,
        namespace: &str,
        name: &str,
        audit_id: Option<&str>,
    ) -> Result<Option<String>, Error> {
        session.require_parent()?;
        let found = missing_as_none(
            self.api
                .read_policy(name, namespace, session.token.expose(), audit_id)
                .await,
            Operation::Other,
        )?;
        Ok(found.map(|response| response.data.policy))
    }

    /// Write an ACL policy in `namespace`.
    #[tracing::instrument(skip_all, err, name = "openbao.write_policy", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn write_policy(
        &self,
        session: &Session,
        namespace: &str,
        name: &str,
        policy: &str,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        session.require_parent()?;
        let body = types::AclPolicyRequest {
            policy: policy.into(),
        };
        self.api
            .write_policy(name, namespace, session.token.expose(), audit_id, &body)
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(())
    }

    /// A role on the `macro` JWT mount in `namespace`.
    #[tracing::instrument(skip_all, err, name = "openbao.team_role", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn team_role(
        &self,
        session: &Session,
        namespace: &str,
        name: &str,
        audit_id: Option<&str>,
    ) -> Result<Option<JwtRoleReading>, Error> {
        session.require_parent()?;
        let found = missing_as_none(
            self.api
                .read_team_role(name, namespace, session.token.expose(), audit_id)
                .await,
            Operation::Other,
        )?;
        Ok(found.map(|response| response.data.into()))
    }

    /// Write a role on the `macro` JWT mount in `namespace`.
    #[tracing::instrument(skip_all, err, name = "openbao.write_team_role", fields(error.type = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    pub async fn write_team_role(
        &self,
        session: &Session,
        namespace: &str,
        name: &str,
        role: &JwtRole,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        session.require_parent()?;
        self.api
            .write_team_role(
                name,
                namespace,
                session.token.expose(),
                audit_id,
                &role.into(),
            )
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(())
    }
}

fn mounts(response: types::MountsResponse) -> BTreeMap<String, Mount> {
    response
        .data
        .into_iter()
        .map(|(path, mount)| (path, mount.into()))
        .collect()
}

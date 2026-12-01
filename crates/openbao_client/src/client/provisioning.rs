//! Team vault provisioning: the provisioner's root login and the create-or-read
//! calls for each piece of one team namespace. Nothing here deletes or replaces.
use super::{OpenBaoClient, Session};
use crate::{Cause, Error, SecretString, error::Operation, generated::types};
use std::{collections::BTreeMap, time::Duration};

/// A namespace as its parent sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamespaceState {
    /// No such namespace.
    Missing,
    /// The namespace exists and is usable.
    Ready,
    /// The namespace is being created or deleted.
    Tainted,
}

/// What a namespace create answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamespaceCreate {
    /// Created, or updated in place because it already existed.
    Created,
    /// Another caller is creating or deleting it; re-read its state.
    Racing,
}

/// What enabling a secrets engine or auth method answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enable {
    /// This call enabled it.
    Enabled,
    /// Something is already mounted at the path; re-read its type.
    AlreadyInUse,
}

/// A mounted secrets engine, auth method, or audit device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mount {
    /// Backend type, such as `kv`, `totp`, `jwt`, or `file`.
    pub kind: String,
    /// Backend options; empty when OpenBao reports none.
    pub options: BTreeMap<String, String>,
}

/// The KV v2 backend's configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KvConfig {
    /// Versions kept per key; 0 is the unconfigured default.
    pub max_versions: u64,
    /// Whether every write needs a check-and-set version.
    pub cas_required: bool,
}

/// A JWT auth method's validation configuration. Public keys are not secret.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JwtConfig {
    /// Trusted PEM public keys, as stored.
    pub validation_public_keys: Vec<String>,
    /// Required `iss`.
    pub bound_issuer: String,
    /// Accepted signing algorithms.
    pub supported_algorithms: Vec<String>,
    /// OIDC discovery URL; empty when unset.
    pub oidc_discovery_url: String,
    /// JWKS URL; empty when unset.
    pub jwks_url: String,
    /// Whether any provider-specific configuration is set.
    pub has_provider_config: bool,
}

/// A JWT role as OpenBao reports it: numbers are numbers, durations seconds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JwtRoleRead {
    /// `jwt` or `oidc`.
    pub role_type: String,
    /// The claim that names the entity alias.
    pub user_claim: String,
    /// Required `sub`.
    pub bound_subject: String,
    /// Accepted `aud` values.
    pub bound_audiences: Vec<String>,
    /// Required claim values. A non-string value is kept as its JSON text, so
    /// it never equals a plain string.
    pub bound_claims: BTreeMap<String, String>,
    /// Claims copied into token metadata, same encoding as `bound_claims`.
    pub claim_mappings: BTreeMap<String, String>,
    /// Clock skew leeway in seconds; -1 disables it.
    pub clock_skew_leeway: i64,
    /// Expiration leeway in seconds; -1 disables it.
    pub expiration_leeway: i64,
    /// Not-before leeway in seconds; -1 disables it.
    pub not_before_leeway: i64,
    /// Policies attached to issued tokens.
    pub token_policies: Vec<String>,
    /// Whether the `default` policy is left off issued tokens.
    pub token_no_default_policy: bool,
    /// Token TTL.
    pub token_ttl: Duration,
    /// Token maximum TTL.
    pub token_max_ttl: Duration,
    /// Token explicit maximum TTL.
    pub token_explicit_max_ttl: Duration,
    /// Periodic token period; zero when unset.
    pub token_period: Duration,
    /// Token use limit; zero when unlimited.
    pub token_num_uses: u64,
    /// CIDRs issued tokens are bound to.
    pub token_bound_cidrs: Vec<String>,
}

/// A JWT role to write. Numbers go on the wire as strings (`"-1"`, `"60s"`),
/// the only form OpenBao 2.7.2 `allowed_parameters` can pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JwtRoleWrite {
    /// `jwt`.
    pub role_type: String,
    /// The claim that names the entity alias.
    pub user_claim: String,
    /// Required `sub`.
    pub bound_subject: String,
    /// Accepted `aud` values.
    pub bound_audiences: Vec<String>,
    /// Required claim values.
    pub bound_claims: BTreeMap<String, String>,
    /// Claims copied into token metadata.
    pub claim_mappings: BTreeMap<String, String>,
    /// Clock skew leeway in seconds; -1 disables it.
    pub clock_skew_leeway: i64,
    /// Expiration leeway in seconds; -1 disables it.
    pub expiration_leeway: i64,
    /// Not-before leeway in seconds; -1 disables it.
    pub not_before_leeway: i64,
    /// Policies attached to issued tokens.
    pub token_policies: Vec<String>,
    /// Whether the `default` policy is left off issued tokens.
    pub token_no_default_policy: bool,
    /// Token TTL, whole seconds.
    pub token_ttl: Duration,
    /// Token maximum TTL, whole seconds.
    pub token_max_ttl: Duration,
    /// Token explicit maximum TTL, whole seconds.
    pub token_explicit_max_ttl: Duration,
}

impl Session {
    /// The same parent token, addressing one child namespace through
    /// `X-Vault-Namespace`. Only a parent session can address a child.
    pub fn in_child(&self, namespace: &str) -> Result<Session, Error> {
        self.require_parent()?;
        if namespace.is_empty() || namespace.contains('/') {
            return Err(Error::local(Cause::InvalidInput));
        }
        Ok(Session {
            token: self.token.clone(),
            namespace: Some(namespace.into()),
            lease: self.lease,
        })
    }
}

impl OpenBaoClient {
    /// Log in through the root `macro-provisioner` JWT mount.
    #[tracing::instrument(skip_all, err, name = "openbao.login_provisioner")]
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
            lease: Duration::from_secs(auth.lease_duration),
        })
    }

    /// A child namespace's state, read with the parent token. Policy denial is
    /// never absence.
    #[tracing::instrument(skip_all, err, name = "openbao.namespace_state")]
    pub async fn namespace_state(
        &self,
        session: &Session,
        path: &str,
        audit_id: Option<&str>,
    ) -> Result<NamespaceState, Error> {
        session.require_parent()?;
        match self
            .api
            .read_namespace(path, session.token.expose(), audit_id)
            .await
            .map_err(|error| Error::generated(error, Operation::Namespace))
        {
            Ok(response) if response.data.tainted => Ok(NamespaceState::Tainted),
            Ok(_) => Ok(NamespaceState::Ready),
            Err(error) if error.cause() == Cause::Namespace => Ok(NamespaceState::Missing),
            Err(error) => Err(error),
        }
    }

    /// Create a child namespace. OpenBao answers an existing one with an
    /// update, so `Created` does not prove this call made it.
    #[tracing::instrument(skip_all, err, name = "openbao.create_namespace")]
    pub async fn create_namespace(
        &self,
        session: &Session,
        path: &str,
        audit_id: Option<&str>,
    ) -> Result<NamespaceCreate, Error> {
        session.require_parent()?;
        match self
            .api
            .create_namespace(
                path,
                session.token.expose(),
                audit_id,
                &types::EmptyRequest(serde_json::Map::new()),
            )
            .await
            .map_err(|error| Error::generated(error, Operation::Other))
        {
            Ok(_) => Ok(NamespaceCreate::Created),
            Err(error) if rejected_with(&error, "being created or deleted") => {
                Ok(NamespaceCreate::Racing)
            }
            Err(error) => Err(error),
        }
    }

    /// The root audit devices, keyed by path (`passwords/`).
    #[tracing::instrument(skip_all, err, name = "openbao.audit_devices")]
    pub async fn audit_devices(
        &self,
        session: &Session,
        audit_id: Option<&str>,
    ) -> Result<BTreeMap<String, Mount>, Error> {
        session.require_parent()?;
        let response = self
            .api
            .read_audit_devices(session.token.expose(), audit_id)
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(response
            .into_inner()
            .data
            .0
            .into_iter()
            .map(|(path, device)| (path, mount(device.type_, device.options)))
            .collect())
    }

    /// The root `macro-lifecycle` JWT configuration: the keys, issuer, and
    /// algorithms the vault trusts for the document storage service.
    #[tracing::instrument(skip_all, err, name = "openbao.read_lifecycle_config")]
    pub async fn lifecycle_config(
        &self,
        session: &Session,
        audit_id: Option<&str>,
    ) -> Result<Option<JwtConfig>, Error> {
        session.require_parent()?;
        missing_as_none(
            self.api
                .read_lifecycle_config(session.token.expose(), audit_id)
                .await
                .map(|response| jwt_config(response.into_inner().data)),
        )
    }

    /// A root `macro-lifecycle` role, or `None` when it does not exist.
    #[tracing::instrument(skip_all, err, name = "openbao.read_lifecycle_role")]
    pub async fn lifecycle_role(
        &self,
        session: &Session,
        name: &str,
        audit_id: Option<&str>,
    ) -> Result<Option<JwtRoleRead>, Error> {
        session.require_parent()?;
        missing_as_none(
            self.api
                .read_lifecycle_role(name, session.token.expose(), audit_id)
                .await
                .map(|response| jwt_role(response.into_inner().data)),
        )
    }

    /// Create or replace a root `macro-lifecycle` role.
    #[tracing::instrument(skip_all, err, name = "openbao.write_lifecycle_role")]
    pub async fn write_lifecycle_role(
        &self,
        session: &Session,
        name: &str,
        role: &JwtRoleWrite,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        session.require_parent()?;
        self.api
            .write_lifecycle_role(
                name,
                session.token.expose(),
                audit_id,
                &jwt_role_request(role),
            )
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(())
    }

    /// The namespace's secrets engines, keyed by path (`passwords/`).
    #[tracing::instrument(skip_all, err, name = "openbao.list_mounts")]
    pub async fn mounts(
        &self,
        session: &Session,
        audit_id: Option<&str>,
    ) -> Result<BTreeMap<String, Mount>, Error> {
        let response = self
            .api
            .list_mounts(session.namespace()?, session.token.expose(), audit_id)
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(mounts(response.into_inner().data))
    }

    /// Enable a secrets engine at `path`.
    #[tracing::instrument(skip_all, err, name = "openbao.enable_mount")]
    pub async fn enable_mount(
        &self,
        session: &Session,
        path: &str,
        engine: &Mount,
        audit_id: Option<&str>,
    ) -> Result<Enable, Error> {
        let body = types::EnableMountRequest {
            type_: engine.kind.clone(),
            options: engine.options.clone(),
        };
        enabled(
            self.api
                .enable_mount(
                    path,
                    session.namespace()?,
                    session.token.expose(),
                    audit_id,
                    &body,
                )
                .await
                .map_err(|error| Error::generated(error, Operation::Other)),
        )
    }

    /// The `passwords` KV v2 configuration, or `None` when it is not mounted.
    #[tracing::instrument(skip_all, err, name = "openbao.read_kv_config")]
    pub async fn kv_config(
        &self,
        session: &Session,
        audit_id: Option<&str>,
    ) -> Result<Option<KvConfig>, Error> {
        missing_as_none(
            self.api
                .read_kv_config(session.namespace()?, session.token.expose(), audit_id)
                .await
                .map(|response| {
                    let data = response.into_inner().data;
                    KvConfig {
                        max_versions: data.max_versions,
                        cas_required: data.cas_required,
                    }
                }),
        )
    }

    /// Write the `passwords` KV v2 configuration.
    #[tracing::instrument(skip_all, err, name = "openbao.write_kv_config")]
    pub async fn write_kv_config(
        &self,
        session: &Session,
        config: KvConfig,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        let body = types::KvConfigRequest {
            max_versions: config.max_versions.to_string(),
            cas_required: config.cas_required,
        };
        self.api
            .write_kv_config(
                session.namespace()?,
                session.token.expose(),
                audit_id,
                &body,
            )
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(())
    }

    /// The namespace's auth methods, keyed by path (`macro/`).
    #[tracing::instrument(skip_all, err, name = "openbao.list_auth")]
    pub async fn auth_methods(
        &self,
        session: &Session,
        audit_id: Option<&str>,
    ) -> Result<BTreeMap<String, Mount>, Error> {
        let response = self
            .api
            .list_auth(session.namespace()?, session.token.expose(), audit_id)
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(mounts(response.into_inner().data))
    }

    /// Enable an auth method of type `kind` at `path`.
    #[tracing::instrument(skip_all, err, name = "openbao.enable_auth")]
    pub async fn enable_auth(
        &self,
        session: &Session,
        path: &str,
        kind: &str,
        audit_id: Option<&str>,
    ) -> Result<Enable, Error> {
        let body = types::EnableAuthRequest { type_: kind.into() };
        enabled(
            self.api
                .enable_auth(
                    path,
                    session.namespace()?,
                    session.token.expose(),
                    audit_id,
                    &body,
                )
                .await
                .map_err(|error| Error::generated(error, Operation::Other)),
        )
    }

    /// The namespace's `macro` JWT configuration, or `None` when unset.
    #[tracing::instrument(skip_all, err, name = "openbao.read_jwt_config")]
    pub async fn jwt_config(
        &self,
        session: &Session,
        audit_id: Option<&str>,
    ) -> Result<Option<JwtConfig>, Error> {
        missing_as_none(
            self.api
                .read_jwt_config(session.namespace()?, session.token.expose(), audit_id)
                .await
                .map(|response| jwt_config(response.into_inner().data)),
        )
    }

    /// Write the namespace's `macro` JWT configuration.
    #[tracing::instrument(skip_all, err, name = "openbao.write_jwt_config")]
    pub async fn write_jwt_config(
        &self,
        session: &Session,
        config: &JwtConfig,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        let body = types::JwtConfigRequest {
            jwt_validation_pubkeys: config.validation_public_keys.clone(),
            bound_issuer: config.bound_issuer.clone(),
            jwt_supported_algs: config.supported_algorithms.clone(),
        };
        self.api
            .write_jwt_config(
                session.namespace()?,
                session.token.expose(),
                audit_id,
                &body,
            )
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(())
    }

    /// An ACL policy's text, or `None` when it does not exist.
    #[tracing::instrument(skip_all, err, name = "openbao.read_acl_policy")]
    pub async fn acl_policy(
        &self,
        session: &Session,
        name: &str,
        audit_id: Option<&str>,
    ) -> Result<Option<String>, Error> {
        missing_as_none(
            self.api
                .read_acl_policy(name, session.namespace()?, session.token.expose(), audit_id)
                .await
                .map(|response| response.into_inner().data.policy),
        )
    }

    /// Create or replace an ACL policy.
    #[tracing::instrument(skip_all, err, name = "openbao.write_acl_policy")]
    pub async fn write_acl_policy(
        &self,
        session: &Session,
        name: &str,
        policy: &str,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        let body = types::AclPolicyRequest {
            policy: policy.into(),
        };
        self.api
            .write_acl_policy(
                name,
                session.namespace()?,
                session.token.expose(),
                audit_id,
                &body,
            )
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(())
    }

    /// A `macro` JWT role in the namespace, or `None` when it does not exist.
    #[tracing::instrument(skip_all, err, name = "openbao.read_jwt_role")]
    pub async fn jwt_role(
        &self,
        session: &Session,
        name: &str,
        audit_id: Option<&str>,
    ) -> Result<Option<JwtRoleRead>, Error> {
        missing_as_none(
            self.api
                .read_jwt_role(name, session.namespace()?, session.token.expose(), audit_id)
                .await
                .map(|response| jwt_role(response.into_inner().data)),
        )
    }

    /// Create or replace a `macro` JWT role in the namespace.
    #[tracing::instrument(skip_all, err, name = "openbao.write_jwt_role")]
    pub async fn write_jwt_role(
        &self,
        session: &Session,
        name: &str,
        role: &JwtRoleWrite,
        audit_id: Option<&str>,
    ) -> Result<(), Error> {
        self.api
            .write_jwt_role(
                name,
                session.namespace()?,
                session.token.expose(),
                audit_id,
                &jwt_role_request(role),
            )
            .await
            .map_err(|error| Error::generated(error, Operation::Other))?;
        Ok(())
    }
}

/// A 400 whose provider message contains `text`. Matching stays inside this
/// crate so callers never read provider messages.
fn rejected_with(error: &Error, text: &str) -> bool {
    error.status() == Some(400)
        && error
            .provider_messages()
            .iter()
            .any(|message| message.expose().contains(text))
}

fn enabled<T>(
    outcome: Result<progenitor_client::ResponseValue<T>, Error>,
) -> Result<Enable, Error> {
    match outcome {
        Ok(_) => Ok(Enable::Enabled),
        Err(error) if rejected_with(&error, "already in use") => Ok(Enable::AlreadyInUse),
        Err(error) => Err(error),
    }
}

fn missing_as_none<T>(
    outcome: Result<T, progenitor_client::Error<types::ErrorResponse>>,
) -> Result<Option<T>, Error> {
    match outcome.map_err(|error| Error::generated(error, Operation::Other)) {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.cause() == Cause::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn mount(kind: String, options: Option<BTreeMap<String, String>>) -> Mount {
    Mount {
        kind,
        options: options.unwrap_or_default(),
    }
}

fn mounts(data: types::Mounts) -> BTreeMap<String, Mount> {
    data.0
        .into_iter()
        .map(|(path, engine)| (path, mount(engine.type_, engine.options)))
        .collect()
}

fn jwt_config(data: types::JwtConfig) -> JwtConfig {
    JwtConfig {
        validation_public_keys: data.jwt_validation_pubkeys.unwrap_or_default(),
        bound_issuer: data.bound_issuer.unwrap_or_default(),
        supported_algorithms: data.jwt_supported_algs.unwrap_or_default(),
        oidc_discovery_url: data.oidc_discovery_url.unwrap_or_default(),
        jwks_url: data.jwks_url.unwrap_or_default(),
        has_provider_config: data
            .provider_config
            .is_some_and(|config| !config.is_empty()),
    }
}

fn claims(values: Option<serde_json::Map<String, serde_json::Value>>) -> BTreeMap<String, String> {
    values
        .unwrap_or_default()
        .into_iter()
        .map(|(claim, value)| match value {
            serde_json::Value::String(text) => (claim, text),
            other => (claim, other.to_string()),
        })
        .collect()
}

fn seconds(value: Option<u64>) -> Duration {
    Duration::from_secs(value.unwrap_or_default())
}

fn jwt_role(data: types::JwtRole) -> JwtRoleRead {
    JwtRoleRead {
        role_type: data.role_type.unwrap_or_default(),
        user_claim: data.user_claim.unwrap_or_default(),
        bound_subject: data.bound_subject.unwrap_or_default(),
        bound_audiences: data.bound_audiences.unwrap_or_default(),
        bound_claims: claims(data.bound_claims),
        claim_mappings: claims(data.claim_mappings),
        clock_skew_leeway: data.clock_skew_leeway.unwrap_or_default(),
        expiration_leeway: data.expiration_leeway.unwrap_or_default(),
        not_before_leeway: data.not_before_leeway.unwrap_or_default(),
        token_policies: data.token_policies.unwrap_or_default(),
        token_no_default_policy: data.token_no_default_policy.unwrap_or_default(),
        token_ttl: seconds(data.token_ttl),
        token_max_ttl: seconds(data.token_max_ttl),
        token_explicit_max_ttl: seconds(data.token_explicit_max_ttl),
        token_period: seconds(data.token_period),
        token_num_uses: data.token_num_uses.unwrap_or_default(),
        token_bound_cidrs: data.token_bound_cidrs.unwrap_or_default(),
    }
}

fn duration_text(value: Duration) -> String {
    format!("{}s", value.as_secs())
}

fn jwt_role_request(role: &JwtRoleWrite) -> types::JwtRoleRequest {
    types::JwtRoleRequest {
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
        token_ttl: duration_text(role.token_ttl),
        token_max_ttl: duration_text(role.token_max_ttl),
        token_explicit_max_ttl: duration_text(role.token_explicit_max_ttl),
    }
}

#[cfg(test)]
mod test;

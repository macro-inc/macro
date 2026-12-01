//! The vault through `openbao_client`, logged in as the provisioner: a JWT
//! signed per request (no token cache) for the root `macro-provisioner` mount.
//! Provider error text never leaves `openbao_client`.
use crate::domain::{
    models::*,
    ports::{AdminError, VaultAdmin, VaultAdminLogin},
};
use async_trait::async_trait;
use chrono::Utc;
use openbao_client::{Cause, OpenBaoClient, SecretString, Session};
use openbao_jwt_signer::{JwtSigner, es256_jwt};
use opentelemetry::trace::TraceContextExt;
use serde::Serialize;
use std::{collections::BTreeMap, sync::Arc};
use tracing_opentelemetry::OpenTelemetrySpanExt;

/// The provisioner's role on the root `macro-provisioner` mount.
const ROLE: &str = "provisioner";
/// `sub` and `aud` the role binds.
const SUBJECT: &str = "macro-openbao-provisioner";
const LOGIN_JWT_LIFETIME_SECONDS: i64 = 60;
const MACRO_AUTH: &str = "macro";
const SERVICE_POLICY: &str = "passwords-service";
const SERVICE_ROLE: &str = "passwords-service";

/// Logs in to the vault as the provisioner.
pub struct OpenBaoVaultAdmin {
    api: OpenBaoClient,
    issuer: String,
    signer: Arc<dyn JwtSigner>,
}

impl OpenBaoVaultAdmin {
    /// The vault at `address`, signing logins with `signer` as `issuer`.
    pub fn new(
        address: &str,
        issuer: String,
        signer: Arc<dyn JwtSigner>,
    ) -> Result<Self, openbao_client::Error> {
        Ok(Self {
            api: OpenBaoClient::new(address)?,
            issuer,
            signer,
        })
    }
}

#[derive(Serialize)]
struct Claims<'a> {
    iss: &'a str,
    sub: &'a str,
    aud: &'a str,
    iat: i64,
    exp: i64,
}

#[async_trait]
impl VaultAdminLogin for OpenBaoVaultAdmin {
    type Admin = OpenBaoAdminSession;

    #[tracing::instrument(
        skip_all,
        err,
        name = "openbao_provisioner.login",
        fields(signer = self.signer.kind(), outcome = tracing::field::Empty)
    )]
    async fn login(&self) -> Result<OpenBaoAdminSession, AdminError> {
        let span = tracing::Span::current();
        let now = Utc::now().timestamp();
        let claims = Claims {
            iss: &self.issuer,
            sub: SUBJECT,
            aud: SUBJECT,
            iat: now,
            exp: now + LOGIN_JWT_LIFETIME_SECONDS,
        };
        let jwt = match es256_jwt(self.signer.as_ref(), &claims).await {
            Ok(jwt) => SecretString::new(jwt),
            Err(_) => {
                span.record("outcome", "signer_failed");
                return Err(AdminError::Signer);
            }
        };
        // The OpenBao audit log carries the trace id, joining it to this trace.
        let audit_id = span.context().span().span_context().trace_id().to_string();
        match self
            .api
            .login_provisioner(ROLE, &jwt, Some(&audit_id))
            .await
        {
            Ok(session) => {
                span.record("outcome", "logged_in");
                Ok(OpenBaoAdminSession {
                    api: self.api.clone(),
                    session,
                    audit_id,
                })
            }
            Err(error) => {
                span.record("outcome", "refused");
                Err(match admin_error(error) {
                    AdminError::Forbidden => AdminError::LoginRefused,
                    other => other,
                })
            }
        }
    }
}

/// One provisioner token, used for one request.
pub struct OpenBaoAdminSession {
    api: OpenBaoClient,
    session: Session,
    audit_id: String,
}

impl OpenBaoAdminSession {
    fn audit_id(&self) -> Option<&str> {
        Some(&self.audit_id)
    }

    fn team(&self, namespace: &Namespace) -> Result<Session, AdminError> {
        self.session
            .in_child(namespace.as_str())
            .map_err(admin_error)
    }
}

#[async_trait]
impl VaultAdmin for OpenBaoAdminSession {
    async fn audit_redacts(&self) -> Result<bool, AdminError> {
        let devices = self
            .api
            .audit_devices(&self.session, self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(devices
            .get("passwords/")
            .and_then(|device| device.options.get("log_raw"))
            .is_some_and(|log_raw| log_raw == "false"))
    }

    async fn service_trust(&self) -> Result<Option<ServiceTrust>, AdminError> {
        let config = self
            .api
            .lifecycle_config(&self.session, self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(config.map(|config| ServiceTrust {
            public_keys: config.validation_public_keys,
            issuer: config.bound_issuer,
            algorithms: config.supported_algorithms,
        }))
    }

    async fn namespace(&self, namespace: &Namespace) -> Result<NamespaceState, AdminError> {
        let state = self
            .api
            .namespace_state(&self.session, namespace.as_str(), self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(match state {
            openbao_client::NamespaceState::Missing => NamespaceState::Missing,
            openbao_client::NamespaceState::Ready => NamespaceState::Ready,
            openbao_client::NamespaceState::Tainted => NamespaceState::Tainted,
        })
    }

    async fn create_namespace(&self, namespace: &Namespace) -> Result<NamespaceCreate, AdminError> {
        let created = self
            .api
            .create_namespace(&self.session, namespace.as_str(), self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(match created {
            openbao_client::NamespaceCreate::Created => NamespaceCreate::Created,
            openbao_client::NamespaceCreate::Racing => NamespaceCreate::Racing,
        })
    }

    async fn lifecycle_role(
        &self,
        namespace: &Namespace,
    ) -> Result<Option<StoredJwtRole>, AdminError> {
        let role = self
            .api
            .lifecycle_role(&self.session, namespace.as_str(), self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(role.map(stored_role))
    }

    async fn write_lifecycle_role(
        &self,
        namespace: &Namespace,
        role: &JwtRole,
    ) -> Result<(), AdminError> {
        self.api
            .write_lifecycle_role(
                &self.session,
                namespace.as_str(),
                &role_write(role),
                self.audit_id(),
            )
            .await
            .map_err(admin_error)
    }

    async fn mounts(&self, namespace: &Namespace) -> Result<BTreeMap<String, Engine>, AdminError> {
        let mounts = self
            .api
            .mounts(&self.team(namespace)?, self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(mounts
            .into_iter()
            .map(|(path, mount)| {
                (
                    mount_path(path),
                    Engine {
                        kind: mount.kind,
                        options: mount.options,
                    },
                )
            })
            .collect())
    }

    async fn enable_mount(
        &self,
        namespace: &Namespace,
        path: &str,
        engine: &Engine,
    ) -> Result<Enable, AdminError> {
        let mount = openbao_client::Mount {
            kind: engine.kind.clone(),
            options: engine.options.clone(),
        };
        let enabled = self
            .api
            .enable_mount(&self.team(namespace)?, path, &mount, self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(enable(enabled))
    }

    async fn kv_config(&self, namespace: &Namespace) -> Result<Option<KvConfig>, AdminError> {
        let config = self
            .api
            .kv_config(&self.team(namespace)?, self.audit_id())
            .await
            .map_err(kv_error)?;
        Ok(config.map(|config| KvConfig {
            max_versions: config.max_versions,
            cas_required: config.cas_required,
        }))
    }

    async fn write_kv_config(
        &self,
        namespace: &Namespace,
        config: KvConfig,
    ) -> Result<(), AdminError> {
        let config = openbao_client::KvConfig {
            max_versions: config.max_versions,
            cas_required: config.cas_required,
        };
        self.api
            .write_kv_config(&self.team(namespace)?, config, self.audit_id())
            .await
            .map_err(kv_error)
    }

    async fn auth_methods(
        &self,
        namespace: &Namespace,
    ) -> Result<BTreeMap<String, String>, AdminError> {
        let methods = self
            .api
            .auth_methods(&self.team(namespace)?, self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(methods
            .into_iter()
            .map(|(path, method)| (mount_path(path), method.kind))
            .collect())
    }

    async fn enable_macro_auth(&self, namespace: &Namespace) -> Result<Enable, AdminError> {
        let enabled = self
            .api
            .enable_auth(&self.team(namespace)?, MACRO_AUTH, "jwt", self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(enable(enabled))
    }

    async fn jwt_config(
        &self,
        namespace: &Namespace,
    ) -> Result<Option<StoredJwtConfig>, AdminError> {
        let config = self
            .api
            .jwt_config(&self.team(namespace)?, self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(config.map(|config| StoredJwtConfig {
            uses_discovery: !config.oidc_discovery_url.is_empty()
                || !config.jwks_url.is_empty()
                || config.has_provider_config,
            trust: ServiceTrust {
                public_keys: config.validation_public_keys,
                issuer: config.bound_issuer,
                algorithms: config.supported_algorithms,
            },
        }))
    }

    async fn write_jwt_config(
        &self,
        namespace: &Namespace,
        trust: &ServiceTrust,
    ) -> Result<(), AdminError> {
        let config = openbao_client::JwtConfig {
            validation_public_keys: trust.public_keys.clone(),
            bound_issuer: trust.issuer.clone(),
            supported_algorithms: trust.algorithms.clone(),
            ..Default::default()
        };
        self.api
            .write_jwt_config(&self.team(namespace)?, &config, self.audit_id())
            .await
            .map_err(admin_error)
    }

    async fn service_policy(&self, namespace: &Namespace) -> Result<Option<String>, AdminError> {
        self.api
            .acl_policy(&self.team(namespace)?, SERVICE_POLICY, self.audit_id())
            .await
            .map_err(admin_error)
    }

    async fn write_service_policy(
        &self,
        namespace: &Namespace,
        policy: &str,
    ) -> Result<(), AdminError> {
        self.api
            .write_acl_policy(
                &self.team(namespace)?,
                SERVICE_POLICY,
                policy,
                self.audit_id(),
            )
            .await
            .map_err(admin_error)
    }

    async fn service_role(
        &self,
        namespace: &Namespace,
    ) -> Result<Option<StoredJwtRole>, AdminError> {
        let role = self
            .api
            .jwt_role(&self.team(namespace)?, SERVICE_ROLE, self.audit_id())
            .await
            .map_err(admin_error)?;
        Ok(role.map(stored_role))
    }

    async fn write_service_role(
        &self,
        namespace: &Namespace,
        role: &JwtRole,
    ) -> Result<(), AdminError> {
        self.api
            .write_jwt_role(
                &self.team(namespace)?,
                SERVICE_ROLE,
                &role_write(role),
                self.audit_id(),
            )
            .await
            .map_err(admin_error)
    }
}

fn admin_error(error: openbao_client::Error) -> AdminError {
    tracing::warn!(
        cause = ?error.cause(),
        status = error.status(),
        "OpenBao provisioning call failed"
    );
    match error.cause() {
        Cause::Authentication => AdminError::Forbidden,
        Cause::Unavailable | Cause::Timeout | Cause::Transport => AdminError::Unavailable,
        Cause::Namespace
        | Cause::CasMismatch
        | Cause::NotFound
        | Cause::Rejected
        | Cause::InvalidResponse
        | Cause::InvalidInput => AdminError::Rejected,
    }
}

/// A just-mounted KV engine answers `passwords/config` with a 400 while it starts.
fn kv_error(error: openbao_client::Error) -> AdminError {
    if error.status() == Some(400) {
        return AdminError::Initializing;
    }
    admin_error(error)
}

fn enable(enabled: openbao_client::Enable) -> Enable {
    match enabled {
        openbao_client::Enable::Enabled => Enable::Enabled,
        openbao_client::Enable::AlreadyInUse => Enable::AlreadyInUse,
    }
}

/// `passwords/` names the mount `passwords`.
fn mount_path(path: String) -> String {
    match path.strip_suffix('/') {
        Some(path) => path.to_owned(),
        None => path,
    }
}

fn stored_role(role: openbao_client::JwtRoleRead) -> StoredJwtRole {
    StoredJwtRole {
        token_period: role.token_period,
        token_num_uses: role.token_num_uses,
        token_bound_cidrs: role.token_bound_cidrs,
        role: JwtRole {
            role_type: role.role_type,
            user_claim: role.user_claim,
            bound_subject: role.bound_subject,
            bound_audiences: role.bound_audiences,
            bound_claims: role.bound_claims,
            claim_mappings: role.claim_mappings,
            clock_skew_leeway: role.clock_skew_leeway,
            expiration_leeway: role.expiration_leeway,
            not_before_leeway: role.not_before_leeway,
            token_policies: role.token_policies,
            token_no_default_policy: role.token_no_default_policy,
            token_ttl: role.token_ttl,
            token_max_ttl: role.token_max_ttl,
            token_explicit_max_ttl: role.token_explicit_max_ttl,
        },
    }
}

fn role_write(role: &JwtRole) -> openbao_client::JwtRoleWrite {
    openbao_client::JwtRoleWrite {
        role_type: role.role_type.clone(),
        user_claim: role.user_claim.clone(),
        bound_subject: role.bound_subject.clone(),
        bound_audiences: role.bound_audiences.clone(),
        bound_claims: role.bound_claims.clone(),
        claim_mappings: role.claim_mappings.clone(),
        clock_skew_leeway: role.clock_skew_leeway,
        expiration_leeway: role.expiration_leeway,
        not_before_leeway: role.not_before_leeway,
        token_policies: role.token_policies.clone(),
        token_no_default_policy: role.token_no_default_policy,
        token_ttl: role.token_ttl,
        token_max_ttl: role.token_max_ttl,
        token_explicit_max_ttl: role.token_explicit_max_ttl,
    }
}

#[cfg(test)]
mod test;

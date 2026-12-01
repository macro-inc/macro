//! What provisioning needs from the vault and from time.
use super::models::*;
use async_trait::async_trait;
use std::{collections::BTreeMap, time::Duration, time::Instant};

/// Why a vault call failed. Carries no provider text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AdminError {
    /// 5xx, timeout, or transport failure: the write may or may not have landed.
    #[error("vault unavailable")]
    Unavailable,
    /// 401 or 403: the provisioner policy does not allow it.
    #[error("vault denied the call")]
    Forbidden,
    /// 400 from `passwords/config` while a just-mounted KV backend starts up.
    #[error("secrets engine still initializing")]
    Initializing,
    /// Any other rejection, or a response that does not decode.
    #[error("vault rejected the call")]
    Rejected,
    /// The provisioner could not sign its login JWT.
    #[error("login signer unavailable")]
    Signer,
    /// The vault refused the provisioner's login: wrong issuer or key, or
    /// `bootstrap_root` never set up its identity.
    #[error("vault refused the provisioner login")]
    LoginRefused,
}

/// Logs the provisioner in. Each login is one short-lived vault session.
#[async_trait]
pub trait VaultAdminLogin: Send + Sync {
    /// The session type.
    type Admin: VaultAdmin;

    /// A fresh session with the provisioner's identity.
    async fn login(&self) -> Result<Self::Admin, AdminError>;
}

/// One provisioner session. Reads return `None` for a missing piece; writes
/// create or replace exactly one piece and never delete.
#[async_trait]
pub trait VaultAdmin: Send + Sync {
    /// Whether the root `passwords/` audit device redacts values.
    async fn audit_redacts(&self) -> Result<bool, AdminError>;
    /// The trust the root `macro-lifecycle` mount was bootstrapped with.
    async fn service_trust(&self) -> Result<Option<ServiceTrust>, AdminError>;

    /// The namespace's state.
    async fn namespace(&self, namespace: &Namespace) -> Result<NamespaceState, AdminError>;
    /// Create the namespace.
    async fn create_namespace(&self, namespace: &Namespace) -> Result<NamespaceCreate, AdminError>;

    /// The namespace's root lifecycle role.
    async fn lifecycle_role(
        &self,
        namespace: &Namespace,
    ) -> Result<Option<StoredJwtRole>, AdminError>;
    /// Write the namespace's root lifecycle role.
    async fn write_lifecycle_role(
        &self,
        namespace: &Namespace,
        role: &JwtRole,
    ) -> Result<(), AdminError>;

    /// Secrets engines in the namespace, keyed by mount path without the slash.
    async fn mounts(&self, namespace: &Namespace) -> Result<BTreeMap<String, Engine>, AdminError>;
    /// Enable a secrets engine at `path`.
    async fn enable_mount(
        &self,
        namespace: &Namespace,
        path: &str,
        engine: &Engine,
    ) -> Result<Enable, AdminError>;

    /// `passwords/config`; `None` when the engine is not mounted.
    async fn kv_config(&self, namespace: &Namespace) -> Result<Option<KvConfig>, AdminError>;
    /// Write `passwords/config`.
    async fn write_kv_config(
        &self,
        namespace: &Namespace,
        config: KvConfig,
    ) -> Result<(), AdminError>;

    /// Auth method types in the namespace, keyed by mount path without the slash.
    async fn auth_methods(
        &self,
        namespace: &Namespace,
    ) -> Result<BTreeMap<String, String>, AdminError>;
    /// Enable the `macro/` JWT auth method.
    async fn enable_macro_auth(&self, namespace: &Namespace) -> Result<Enable, AdminError>;

    /// `auth/macro/config`.
    async fn jwt_config(
        &self,
        namespace: &Namespace,
    ) -> Result<Option<StoredJwtConfig>, AdminError>;
    /// Write `auth/macro/config`.
    async fn write_jwt_config(
        &self,
        namespace: &Namespace,
        trust: &ServiceTrust,
    ) -> Result<(), AdminError>;

    /// The `passwords-service` policy text.
    async fn service_policy(&self, namespace: &Namespace) -> Result<Option<String>, AdminError>;
    /// Write the `passwords-service` policy.
    async fn write_service_policy(
        &self,
        namespace: &Namespace,
        policy: &str,
    ) -> Result<(), AdminError>;

    /// The `passwords-service` role.
    async fn service_role(
        &self,
        namespace: &Namespace,
    ) -> Result<Option<StoredJwtRole>, AdminError>;
    /// Write the `passwords-service` role.
    async fn write_service_role(
        &self,
        namespace: &Namespace,
        role: &JwtRole,
    ) -> Result<(), AdminError>;
}

/// Time, for the deadline and retry backoff; a fake in tests.
#[async_trait]
pub trait Clock: Send + Sync {
    /// Now.
    fn now(&self) -> Instant;
    /// Wait for `duration`.
    async fn sleep(&self, duration: Duration);
}

/// The provisioner as inbound adapters call it.
#[async_trait]
pub trait TeamVaults: Send + Sync {
    /// Create whatever is missing of `team`'s vault and verify the rest. The
    /// namespace is created only while `budget`, counted from now, remains.
    async fn provision(
        &self,
        team: TeamId,
        budget: Duration,
    ) -> Result<Provisioned, ProvisionError>;
    /// Read `team`'s vault state without writing.
    async fn inspect(&self, team: TeamId) -> Result<Readiness, ProvisionError>;
}

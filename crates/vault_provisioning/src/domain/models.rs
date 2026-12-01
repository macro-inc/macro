//! What a team vault is made of, and what provisioning one can answer.
use std::{collections::BTreeMap, time::Duration};
use uuid::Uuid;

/// A Macro team. Its id is an opaque UUID, safe to record on spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TeamId(pub Uuid);

/// A team's child namespace, `team-{uuid}`. Built only from a [`TeamId`], so
/// the provisioner can never address any other namespace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Namespace(String);

impl Namespace {
    /// The namespace that holds `team`'s vault.
    pub fn of(team: TeamId) -> Self {
        Self(format!("team-{}", team.0))
    }

    /// The namespace path, without a trailing slash.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One piece of a team vault, in the order provisioning creates them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Piece {
    /// Root `macro-lifecycle` role that lets the document storage service purge the namespace.
    LifecycleRole,
    /// The child namespace.
    Namespace,
    /// `passwords/` KV v2 secrets engine.
    PasswordsMount,
    /// `totp/` secrets engine.
    TotpMount,
    /// `passwords/config`: version limit and check-and-set.
    KvConfig,
    /// `macro/` JWT auth method.
    MacroAuth,
    /// `auth/macro/config`: the keys and issuer the service signs with.
    JwtConfig,
    /// `passwords-service` ACL policy.
    ServicePolicy,
    /// `passwords-service` JWT role.
    ServiceRole,
}

impl Piece {
    /// Stable snake_case name for spans and responses.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LifecycleRole => "lifecycle_role",
            Self::Namespace => "namespace",
            Self::PasswordsMount => "passwords_mount",
            Self::TotpMount => "totp_mount",
            Self::KvConfig => "kv_config",
            Self::MacroAuth => "macro_auth",
            Self::JwtConfig => "jwt_config",
            Self::ServicePolicy => "service_policy",
            Self::ServiceRole => "service_role",
        }
    }
}

/// A team vault's state, read without writing anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    /// No namespace, even if its lifecycle role exists.
    Absent,
    /// Some pieces are missing; provisioning would finish it.
    Partial,
    /// Every piece exists and matches the spec.
    Ready,
    /// This piece exists but differs from the spec; provisioning refuses it.
    Incompatible(Piece),
}

/// A provisioning call that left the team vault ready.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Provisioned {
    /// Pieces this call wrote, in order. Empty for a healthy team.
    pub created: Vec<Piece>,
}

impl Provisioned {
    /// Whether this call wrote anything.
    pub fn created_any(&self) -> bool {
        !self.created.is_empty()
    }
}

/// Why a team vault could not be provisioned or inspected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProvisionError {
    /// A piece exists but differs from the spec; nothing was changed.
    #[error("existing {} differs from the team vault spec", .0.as_str())]
    Incompatible(Piece),
    /// The deadline passed before the namespace was created; nothing was created.
    #[error("deadline passed before the namespace was created")]
    DeadlinePassed,
    /// The namespace stayed mid-creation or mid-deletion past the retry bound.
    #[error("namespace is being created or deleted")]
    NamespaceBusy,
    /// The vault or the signer could not do it now.
    #[error("vault provisioning unavailable: {0:?}")]
    Unavailable(UnavailableCause),
}

/// Why provisioning was unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnavailableCause {
    /// The vault has no redacting `passwords/` audit device. An operator error.
    AuditNotRedacting,
    /// The root `macro-lifecycle` configuration is missing: `bootstrap_root` never ran.
    NotBootstrapped,
    /// The vault denied a write: the provisioner policy drifted from the spec.
    Forbidden,
    /// The provisioner could not sign its login.
    Signer,
    /// The vault refused the provisioner's login.
    LoginRefused,
    /// The vault failed, timed out, or answered something unexpected.
    Vault,
}

impl UnavailableCause {
    /// Stable snake_case name for spans and responses.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AuditNotRedacting => "audit_not_redacting",
            Self::NotBootstrapped => "not_bootstrapped",
            Self::Forbidden => "forbidden",
            Self::Signer => "signer",
            Self::LoginRefused => "login_refused",
            Self::Vault => "vault",
        }
    }
}

/// What a namespace looks like from its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamespaceState {
    /// It does not exist.
    Missing,
    /// It exists and is usable.
    Ready,
    /// It is being created or deleted.
    Tainted,
}

/// What a namespace create answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamespaceCreate {
    /// Created (or, already existing, updated in place).
    Created,
    /// Another caller is creating or deleting it.
    Racing,
}

/// What enabling a secrets engine or auth method answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enable {
    /// This call enabled it.
    Enabled,
    /// Something already occupies the path.
    AlreadyInUse,
}

/// A secrets engine at a mount path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Engine {
    /// Engine type, such as `kv` or `totp`.
    pub kind: String,
    /// Engine options, such as `version = 2`.
    pub options: BTreeMap<String, String>,
}

/// `passwords/config`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KvConfig {
    /// Versions kept per key.
    pub max_versions: u64,
    /// Whether every write needs a check-and-set version.
    pub cas_required: bool,
}

/// The keys, issuer, and algorithms a vault trusts for the document storage
/// service's login JWTs. Public keys only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceTrust {
    /// PEM public keys.
    pub public_keys: Vec<String>,
    /// Required `iss`.
    pub issuer: String,
    /// Accepted algorithms.
    pub algorithms: Vec<String>,
}

/// A JWT auth configuration as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredJwtConfig {
    /// Static keys, issuer, and algorithms.
    pub trust: ServiceTrust,
    /// Whether OIDC discovery, a JWKS URL, or provider config is set.
    pub uses_discovery: bool,
}

/// A JWT role, as the spec declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JwtRole {
    /// `jwt`.
    pub role_type: String,
    /// The claim that names the entity alias.
    pub user_claim: String,
    /// Required `sub`.
    pub bound_subject: String,
    /// Accepted `aud` values.
    pub bound_audiences: Vec<String>,
    /// Required claim values; always the team id.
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
    /// Token TTL.
    pub token_ttl: Duration,
    /// Token maximum TTL.
    pub token_max_ttl: Duration,
    /// Token explicit maximum TTL.
    pub token_explicit_max_ttl: Duration,
}

/// A JWT role as stored, with the token settings the spec never sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredJwtRole {
    /// The fields the spec declares.
    pub role: JwtRole,
    /// Periodic token period; zero when unset.
    pub token_period: Duration,
    /// Token use limit; zero when unlimited.
    pub token_num_uses: u64,
    /// CIDRs tokens are bound to; empty when unbound.
    pub token_bound_cidrs: Vec<String>,
}

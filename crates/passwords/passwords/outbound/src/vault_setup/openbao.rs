//! The scoped OpenBao provisioner, run inside DSS: the Rust port of
//! `provision_team(..., overwrite=False)` in `infra/openbao/openbao_provisioning.py`.
//!
//! It logs in at the root `macro-provisioner` JWT mount with a JWT from the
//! provider's `LoginSigner` (one ES256 key and issuer), creates whatever of the
//! team's vault is missing and verifies the rest. A piece that differs is
//! `Incompatible` and nothing is written over it. The provisioner's root policy
//! (`render_provisioner_policy`) pins every parameter sent here, so numbers and
//! durations go as strings.
use crate::openbao::{
    audit_id,
    signer::{ALGORITHM, LoginSigner},
};
use async_trait::async_trait;
use openbao_client::{
    Cause, Error as ProviderError, JwtConfig, JwtRole, KvConfig, Mount, OpenBaoClient, Session,
};
use passwords_core::{
    models::{Error, TeamId},
    ports::{Provisioned, SetupError, VaultSetup},
};
use std::{collections::BTreeMap, future::Future, sync::Arc, time::Duration};
use tokio::time::Instant;

const PROVISIONER_MOUNT_ROLE: &str = "provisioner";
const PROVISIONER_SUBJECT: &str = "macro-openbao-provisioner";
const SERVICE_ROLE: &str = "passwords-service";
const SERVICE_POLICY_NAME: &str = "passwords-service";
const LIFECYCLE_POLICY: &str = "passwords-lifecycle";
const SERVICE_POLICY: &str = concat!(
    "path \"passwords/data/*\" { capabilities = [\"create\", \"read\", \"update\"] }\n",
    "path \"passwords/metadata/*\" { capabilities = [\"read\"] }\n",
    "path \"passwords/destroy/*\" { capabilities = [\"update\"] }\n",
    "path \"totp/keys/*\" { capabilities = [\"create\", \"update\", \"delete\"] }\n",
    "path \"totp/code/*\" { capabilities = [\"read\"] }",
);
const KV: KvConfig = KvConfig {
    max_versions: 100,
    cas_required: true,
};
/// A mount another caller just enabled may still be initializing, and reads or
/// writes racing concurrent writes can briefly fail: re-read within this bound.
const RETRY_DELAYS: [Duration; 8] = [
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(500),
    Duration::from_millis(500),
    Duration::from_millis(500),
    Duration::from_millis(500),
];

/// One piece of a team's vault, named as the Python provisioner names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    LifecycleRole,
    Namespace,
    PasswordsMount,
    TotpMount,
    KvConfig,
    AuthMount,
    JwtConfig,
    ServicePolicy,
    ServiceRole,
}

impl Piece {
    fn as_str(self) -> &'static str {
        match self {
            Self::LifecycleRole => "lifecycle role",
            Self::Namespace => "namespace",
            Self::PasswordsMount => "passwords mount",
            Self::TotpMount => "totp mount",
            Self::KvConfig => "passwords KV config",
            Self::AuthMount => "macro auth mount",
            Self::JwtConfig => "JWT config",
            Self::ServicePolicy => "passwords-service policy",
            Self::ServiceRole => "passwords-service role",
        }
    }
}

/// Why a provision did not confirm the vault. Only `Incompatible` is final.
#[derive(Debug)]
pub(crate) enum Failure {
    Incompatible(Piece),
    /// The deadline passed before the namespace was created.
    DeadlineExceeded,
    /// The namespace stayed mid-creation or mid-deletion past the retry bound.
    NamespaceBusy,
    /// The vault has no redacting `passwords` audit device.
    AuditNotRedacting,
    /// A typed provider failure; a rejected login means the provisioner mount
    /// is not bootstrapped (or trusts another key).
    Provider(ProviderError),
    /// The signer could not sign or give its public key.
    Signing,
}

impl From<ProviderError> for Failure {
    fn from(error: ProviderError) -> Self {
        Self::Provider(error)
    }
}

impl Failure {
    fn outcome(&self) -> &'static str {
        match self {
            Self::Incompatible(_) => "incompatible",
            Self::DeadlineExceeded => "deadline",
            Self::NamespaceBusy => "namespace_busy",
            Self::AuditNotRedacting => "audit_not_redacting",
            Self::Provider(error) if error.cause() == Cause::Authentication => "denied",
            Self::Provider(_) => "unavailable",
            Self::Signing => "signing_failed",
        }
    }

    /// Stable, groupable kind for `error.type`: the OpenBao cause for a
    /// provider failure (`authentication`, `timeout`, `transport`, ...),
    /// otherwise the outcome.
    fn error_type(&self) -> &'static str {
        match self {
            Self::Provider(error) => error.cause().as_str(),
            failure => failure.outcome(),
        }
    }
}

impl From<Failure> for SetupError {
    fn from(failure: Failure) -> Self {
        setup_error(&failure)
    }
}

/// What a create-only step did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// It already matched; nothing was written.
    Present,
    /// This call wrote it.
    Created,
    /// A concurrent caller's identical write won.
    Kept,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NamespaceState {
    Missing,
    Busy,
    Ready,
}

/// Provisioner tokens have a 60-second maximum TTL; a longer lease from
/// OpenBao is never trusted beyond it.
const MAX_LEASE: Duration = Duration::from_secs(60);

/// A cached provisioner token is reused only while more than this much of its
/// lease remains: enough for an 8-second setup attempt plus margin.
const REFRESH_MARGIN: Duration = Duration::from_secs(20);

struct CachedSession {
    session: Session,
    refresh_at: Instant,
    generation: u64,
}

#[derive(Default)]
struct SessionCache {
    cached: Option<CachedSession>,
    generation: u64,
}

/// Creates a team's missing vault with the provisioner's scoped identity.
pub struct OpenBaoVaultSetup {
    api: OpenBaoClient,
    signer: Arc<LoginSigner>,
    session: tokio::sync::Mutex<SessionCache>,
}

impl OpenBaoVaultSetup {
    /// The same origin and signer as `OpenBaoProvider`: the provisioner mount
    /// trusts the Passwords key, and each team's JWT config pins its public half.
    pub fn new(address: String, signer: Arc<LoginSigner>) -> Result<Self, Error> {
        Ok(Self {
            api: OpenBaoClient::new(&address).map_err(|_| Error::Invalid)?,
            signer,
            session: tokio::sync::Mutex::new(SessionCache::default()),
        })
    }

    async fn login(&self, audit: &str) -> Result<Session, Failure> {
        let jwt = self
            .signer
            .sign(PROVISIONER_SUBJECT, PROVISIONER_SUBJECT, None, audit)
            .await
            .map_err(|_| Failure::Signing)?;
        Ok(self
            .api
            .login_provisioner(PROVISIONER_MOUNT_ROLE, &jwt, Some(audit))
            .await?)
    }

    /// Returns the cached provisioner session, or logs in once when absent,
    /// near expiry, or after the caller observed a rejection on `rejected`.
    async fn acquire_session(
        &self,
        audit: &str,
        rejected: Option<u64>,
    ) -> Result<(Session, bool, u64), Failure> {
        let mut cache = self.session.lock().await;
        if let Some(entry) = cache.cached.as_ref()
            && Instant::now() < entry.refresh_at
            && Some(entry.generation) != rejected
        {
            return Ok((entry.session.clone(), true, entry.generation));
        }
        cache.cached = None;
        // Count the lease from before login so a slow response cannot extend it.
        let requested = Instant::now();
        let session = self.login(audit).await?;
        cache.generation += 1;
        let generation = cache.generation;
        if let Some(refresh_at) = session
            .lease_duration()
            .min(MAX_LEASE)
            .checked_sub(REFRESH_MARGIN)
            .and_then(|usable| requested.checked_add(usable))
        {
            cache.cached = Some(CachedSession {
                session: session.clone(),
                refresh_at,
                generation,
            });
        }
        Ok((session, false, generation))
    }

    /// Everything `provision` does, with `deadline` checked right before the
    /// namespace is created. Returns the pieces this call wrote, in order.
    pub(crate) async fn run(&self, team: TeamId, deadline: Instant) -> Result<Vec<Piece>, Failure> {
        let audit = audit_id();
        let audit = audit.as_str();
        let mut created = Vec::new();
        let (session, cache_hit, generation) = self.acquire_session(audit, None).await?;
        match self
            .run_with_session(&session, team, deadline, audit, &mut created)
            .await
        {
            // Every step is create-only and verifies existing pieces, so
            // retrying once with a fresh token after a cached token expires or
            // is revoked is safe; a freshly issued token denial is not retried.
            Err(Failure::Provider(ref error))
                if error.cause() == Cause::Authentication && cache_hit =>
            {
                let (session, _, _) = self.acquire_session(audit, Some(generation)).await?;
                self.run_with_session(&session, team, deadline, audit, &mut created)
                    .await?;
                Ok(created)
            }
            Ok(()) => Ok(created),
            Err(error) => Err(error),
        }
    }

    async fn run_with_session(
        &self,
        session: &Session,
        team: TeamId,
        deadline: Instant,
        audit: &str,
        created: &mut Vec<Piece>,
    ) -> Result<(), Failure> {
        // Read before any write, so a signer failure leaves nothing half made.
        let public_key = self
            .signer
            .public_key_pem()
            .await
            .map_err(|_| Failure::Signing)?;
        let namespace = format!("team-{}", team.0);
        let namespace = namespace.as_str();

        let audits = self.api.audit_devices(session, Some(audit)).await?;
        let redacting = audits
            .get("passwords/")
            .and_then(|options| options.get("log_raw"))
            .is_some_and(|log_raw| log_raw == "false");
        if !redacting {
            return Err(Failure::AuditNotRedacting);
        }

        // The lifecycle role comes first, so any namespace that exists can always
        // be erased by the document storage service's purge.
        let state = self.namespace_state(session, namespace, audit).await?;
        let lifecycle = lifecycle_role(team);
        let legacy_lifecycle = legacy_lifecycle_role(team);
        let step = self
            .ensure(
                Piece::LifecycleRole,
                || self.api.lifecycle_role(session, namespace, Some(audit)),
                || {
                    self.api
                        .write_lifecycle_role(session, namespace, &lifecycle, Some(audit))
                },
                |found| {
                    (found.role == lifecycle || found.role == legacy_lifecycle)
                        && !found.token_limits
                },
                false,
            )
            .await?;
        record(created, Piece::LifecycleRole, step);
        // A namespace another caller is still creating reads as busy: wait for it.
        if state != NamespaceState::Ready
            && self
                .create_namespace(session, namespace, deadline, audit)
                .await?
        {
            created.push(Piece::Namespace);
        }

        self.mounts(session, namespace, audit, created).await?;

        let kv = retry_read(true, || self.api.kv_config(session, namespace, Some(audit))).await?;
        match kv_state(kv.as_ref()) {
            KvState::Ok => {}
            KvState::Differs => return Err(Failure::Incompatible(Piece::KvConfig)),
            KvState::Missing => {
                let step = write_verified(
                    true,
                    || {
                        self.api
                            .write_kv_config(session, namespace, &KV, Some(audit))
                    },
                    || self.api.kv_config(session, namespace, Some(audit)),
                    |found| kv_state(Some(found)) == KvState::Ok,
                )
                .await?;
                record(created, Piece::KvConfig, step);
            }
        }

        let auths = retry_read(false, || async {
            self.api
                .auth_methods(session, namespace, Some(audit))
                .await
                .map(Some)
        })
        .await?
        .unwrap_or_default();
        match auths.get("macro/") {
            Some(mount) if mount.kind != "jwt" => {
                return Err(Failure::Incompatible(Piece::AuthMount));
            }
            Some(_) => {}
            None => match self
                .api
                .enable_auth_method(session, namespace, "macro", "jwt", Some(audit))
                .await
            {
                Ok(()) => created.push(Piece::AuthMount),
                Err(error) if error.cause() == Cause::PathInUse => {
                    let auths = self
                        .api
                        .auth_methods(session, namespace, Some(audit))
                        .await?;
                    if auths.get("macro/").map(|mount| mount.kind.as_str()) != Some("jwt") {
                        return Err(Failure::Incompatible(Piece::AuthMount));
                    }
                }
                Err(error) => return Err(error.into()),
            },
        }

        let config = JwtConfig {
            validation_keys: vec![public_key.to_owned()],
            issuer: self.signer.issuer().to_owned(),
            algorithms: vec![ALGORITHM.to_owned()],
        };
        let step = self
            .ensure(
                Piece::JwtConfig,
                || self.api.jwt_config(session, namespace, Some(audit)),
                || {
                    self.api
                        .write_jwt_config(session, namespace, &config, Some(audit))
                },
                |found| {
                    !found.remote_keys
                        && found
                            .config
                            .validation_keys
                            .iter()
                            .map(|key| key.trim())
                            .eq(config.validation_keys.iter().map(String::as_str))
                        && found.config.issuer == config.issuer
                        && found.config.algorithms == config.algorithms
                },
                false,
            )
            .await?;
        record(created, Piece::JwtConfig, step);

        let step = self
            .ensure(
                Piece::ServicePolicy,
                || {
                    self.api
                        .policy(session, namespace, SERVICE_POLICY_NAME, Some(audit))
                },
                || {
                    self.api.write_policy(
                        session,
                        namespace,
                        SERVICE_POLICY_NAME,
                        SERVICE_POLICY,
                        Some(audit),
                    )
                },
                |found| found == SERVICE_POLICY,
                false,
            )
            .await?;
        record(created, Piece::ServicePolicy, step);

        let service = service_role(team);
        let step = self
            .ensure(
                Piece::ServiceRole,
                || {
                    self.api
                        .team_role(session, namespace, SERVICE_ROLE, Some(audit))
                },
                || {
                    self.api.write_team_role(
                        session,
                        namespace,
                        SERVICE_ROLE,
                        &service,
                        Some(audit),
                    )
                },
                |found| found.role == service && !found.token_limits,
                false,
            )
            .await?;
        record(created, Piece::ServiceRole, step);
        Ok(())
    }

    async fn namespace_state(
        &self,
        session: &Session,
        namespace: &str,
        audit: &str,
    ) -> Result<NamespaceState, ProviderError> {
        let found = retry_read(false, || {
            self.api.namespace(session, namespace, Some(audit))
        })
        .await?;
        Ok(match found {
            None => NamespaceState::Missing,
            Some(found) if found.tainted => NamespaceState::Busy,
            Some(_) => NamespaceState::Ready,
        })
    }

    /// True when this call created the namespace. A namespace another caller is
    /// creating (or deleting) is re-read until it settles.
    async fn create_namespace(
        &self,
        session: &Session,
        namespace: &str,
        deadline: Instant,
        audit: &str,
    ) -> Result<bool, Failure> {
        for delay in RETRY_DELAYS {
            match self.namespace_state(session, namespace, audit).await? {
                NamespaceState::Ready => return Ok(false),
                NamespaceState::Busy => {}
                NamespaceState::Missing => {
                    if Instant::now() >= deadline {
                        return Err(Failure::DeadlineExceeded);
                    }
                    match self
                        .api
                        .create_namespace(session, namespace, Some(audit))
                        .await
                    {
                        Ok(()) => return Ok(true),
                        Err(error) if error.cause() == Cause::NamespaceBusy => {}
                        Err(error) => return Err(error.into()),
                    }
                }
            }
            tokio::time::sleep(delay).await;
        }
        Err(Failure::NamespaceBusy)
    }

    /// The `passwords` KV v2 and `totp` mounts.
    async fn mounts(
        &self,
        session: &Session,
        namespace: &str,
        audit: &str,
        created: &mut Vec<Piece>,
    ) -> Result<(), Failure> {
        let list = || async {
            self.api
                .mounts(session, namespace, Some(audit))
                .await
                .map(Some)
        };
        let mounts = retry_read(false, list).await?.unwrap_or_default();
        let expected = [
            (Piece::PasswordsMount, "passwords", "kv"),
            (Piece::TotpMount, "totp", "totp"),
        ];
        let mut missing = false;
        for (piece, path, kind) in expected {
            match mounts.get(&format!("{path}/")) {
                Some(mount) if !mount_matches(mount, kind) => {
                    return Err(Failure::Incompatible(piece));
                }
                Some(_) => {}
                None => {
                    missing = true;
                    let options = if kind == "kv" {
                        BTreeMap::from([("version".to_owned(), "2".to_owned())])
                    } else {
                        BTreeMap::new()
                    };
                    match self
                        .api
                        .enable_mount(session, namespace, path, kind, &options, Some(audit))
                        .await
                    {
                        Ok(()) => created.push(piece),
                        Err(error) if error.cause() == Cause::PathInUse => {}
                        Err(error) => return Err(error.into()),
                    }
                }
            }
        }
        if !missing {
            return Ok(());
        }

        // Re-read: a concurrent caller may have won, with a different type.
        let mounts = retry_read(false, list).await?.unwrap_or_default();
        for (piece, path, kind) in expected {
            if mounts
                .get(&format!("{path}/"))
                .map(|mount| mount.kind.as_str())
                != Some(kind)
            {
                return Err(Failure::Incompatible(piece));
            }
        }
        Ok(())
    }

    /// Create-if-missing one config, policy or role: an existing one must match.
    async fn ensure<Found, Read, Reading, Write, Writing>(
        &self,
        piece: Piece,
        read: Read,
        write: Write,
        matches: impl Fn(&Found) -> bool,
        retry_400: bool,
    ) -> Result<Step, Failure>
    where
        Read: Fn() -> Reading,
        Reading: Future<Output = Result<Option<Found>, ProviderError>>,
        Write: Fn() -> Writing,
        Writing: Future<Output = Result<(), ProviderError>>,
    {
        match retry_read(retry_400, &read).await? {
            Some(found) if matches(&found) => Ok(Step::Present),
            Some(_) => Err(Failure::Incompatible(piece)),
            None => Ok(write_verified(retry_400, write, read, matches).await?),
        }
    }
}

fn record(created: &mut Vec<Piece>, piece: Piece, step: Step) {
    if step == Step::Created {
        created.push(piece);
    }
}

fn mount_matches(mount: &Mount, kind: &str) -> bool {
    mount.kind == kind
        && (kind != "kv" || mount.options.get("version").map(String::as_str) == Some("2"))
}

#[derive(PartialEq, Eq)]
enum KvState {
    Missing,
    Ok,
    Differs,
}

/// An unconfigured KV v2 mount reads as `max_versions=0`, `cas_required=false`.
fn kv_state(config: Option<&KvConfig>) -> KvState {
    match config {
        None => KvState::Missing,
        Some(config) if config.max_versions == 0 && !config.cas_required => KvState::Missing,
        Some(config) if *config == KV => KvState::Ok,
        Some(_) => KvState::Differs,
    }
}

/// A read that tolerates transient failures: 5xx (reads racing concurrent
/// writes) and, for a mount that may still be initializing, 400.
fn transient(error: &ProviderError, retry_400: bool) -> bool {
    let status = error.status().unwrap_or_default();
    status >= 500 || (retry_400 && status == 400)
}

async fn retry_read<Found, Read, Reading>(
    retry_400: bool,
    read: Read,
) -> Result<Option<Found>, ProviderError>
where
    Read: Fn() -> Reading,
    Reading: Future<Output = Result<Option<Found>, ProviderError>>,
{
    let mut delays = RETRY_DELAYS.iter();
    loop {
        match read().await {
            Err(error) if transient(&error, retry_400) => match delays.next() {
                Some(delay) => {
                    retrying(&error);
                    tokio::time::sleep(*delay).await;
                }
                None => return Err(error),
            },
            outcome => return outcome,
        }
    }
}

/// Write one piece. Concurrent writes to one path can fail with a 500
/// ("transaction commit failed"), and a just-mounted KV backend answers 400
/// while it initializes: re-read, and a match means a concurrent caller's
/// identical write won. Authorization failures are never retried.
async fn write_verified<Found, Write, Writing, Read, Reading>(
    retry_400: bool,
    write: Write,
    read: Read,
    matches: impl Fn(&Found) -> bool,
) -> Result<Step, ProviderError>
where
    Write: Fn() -> Writing,
    Writing: Future<Output = Result<(), ProviderError>>,
    Read: Fn() -> Reading,
    Reading: Future<Output = Result<Option<Found>, ProviderError>>,
{
    let mut delays = RETRY_DELAYS.iter();
    loop {
        let error = match write().await {
            Ok(()) => return Ok(Step::Created),
            Err(error) if transient(&error, retry_400) => error,
            Err(error) => return Err(error),
        };
        if retry_read(retry_400, &read)
            .await?
            .is_some_and(|found| matches(&found))
        {
            return Ok(Step::Kept);
        }
        match delays.next() {
            Some(delay) => {
                retrying(&error);
                tokio::time::sleep(*delay).await;
            }
            None => return Err(error),
        }
    }
}

/// One event per retried call on the setup span, so a slow or failed setup
/// shows which calls OpenBao kept failing and how.
fn retrying(error: &ProviderError) {
    tracing::info!(
        openbao.operation = error.operation(),
        error.type = error.cause().as_str(),
        openbao.reason = error.reason().as_str(),
        http.response.status_code = error.status().map(i64::from),
        "openbao transient failure; retrying"
    );
}

/// No clock leeway and 60-second, default-policy-free tokens, as the
/// provisioner policy pins them.
fn pinned_role(
    user_claim: &str,
    subject: &str,
    audience: &str,
    policy: &str,
    team: TeamId,
) -> JwtRole {
    JwtRole {
        role_type: "jwt".into(),
        user_claim: user_claim.into(),
        bound_subject: subject.into(),
        bound_audiences: vec![audience.into()],
        bound_claims: BTreeMap::from([("team_id".to_owned(), team.0.to_string())]),
        claim_mappings: BTreeMap::from([("audit_id".to_owned(), "audit_id".to_owned())]),
        clock_skew_leeway: -1,
        expiration_leeway: -1,
        not_before_leeway: -1,
        token_policies: vec![policy.into()],
        token_no_default_policy: true,
        token_ttl: 60,
        token_max_ttl: 60,
        token_explicit_max_ttl: 60,
    }
}

fn service_role(team: TeamId) -> JwtRole {
    pinned_role(
        "sub",
        "macro-passwords-service",
        "macro-passwords",
        SERVICE_POLICY_NAME,
        team,
    )
}

/// `user_claim=team_id` makes the team ID the entity alias name, which the
/// templated `passwords-lifecycle` policy turns into the one deletable namespace.
fn lifecycle_role(team: TeamId) -> JwtRole {
    pinned_role(
        "team_id",
        "macro-passwords-lifecycle",
        "macro-passwords-lifecycle",
        LIFECYCLE_POLICY,
        team,
    )
}

/// The lifecycle role the earlier per-team provisioning wrote: `user_claim=sub`
/// and a policy of its own, `passwords-lifecycle-<team>`, that may read and
/// delete exactly this namespace. Purge logs in to it the same way, so such a
/// team is ready, not incompatible.
fn legacy_lifecycle_role(team: TeamId) -> JwtRole {
    pinned_role(
        "sub",
        "macro-passwords-lifecycle",
        "macro-passwords-lifecycle",
        &format!("{LIFECYCLE_POLICY}-{}", team.0),
        team,
    )
}

/// Why setup failed, from fixed categories only: OpenBao's own messages are
/// reduced to a `Reason`, never quoted.
impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Provider(error) => {
                write!(
                    formatter,
                    "{} failed: {}",
                    error.operation().unwrap_or("openbao call"),
                    error.cause().as_str()
                )?;
                if let Some(status) = error.status() {
                    write!(formatter, ", status {status}")?;
                }
                write!(formatter, ", {}", error.reason().as_str())
            }
            Self::Incompatible(piece) => write!(formatter, "incompatible {}", piece.as_str()),
            Self::DeadlineExceeded => formatter.write_str("deadline passed"),
            Self::NamespaceBusy => formatter.write_str("namespace stayed busy"),
            Self::AuditNotRedacting => formatter.write_str("no redacting passwords audit device"),
            Self::Signing => formatter.write_str("provisioner JWT signing failed"),
        }
    }
}

/// Record why setup failed on the current `passwords.vault.*` span and mark it
/// failed, so the alerting error span carries its cause: which OpenBao call,
/// its cause, status and reason (sealed, permission_denied, connect, ...).
fn record_failure(failure: &Failure) {
    let span = tracing::Span::current();
    span.record("outcome", failure.outcome());
    span.record("error.type", failure.error_type());
    match failure {
        Failure::Provider(error) => {
            if let Some(operation) = error.operation() {
                span.record("openbao.operation", operation);
            }
            span.record("openbao.reason", error.reason().as_str());
            if let Some(status) = error.status() {
                span.record("http.response.status_code", i64::from(status));
            }
        }
        Failure::Incompatible(piece) => {
            span.record("piece", piece.as_str());
        }
        _ => {}
    }
    tracing::error!(
        error = %format_args!("{}: {failure}", setup_error(failure)),
        error.type = failure.error_type(),
        "passwords vault provisioner failed"
    );
}

/// The port's error for a failure: only `Incompatible` is final.
fn setup_error(failure: &Failure) -> SetupError {
    match failure {
        Failure::Incompatible(_) => SetupError::Incompatible,
        _ => SetupError::Unavailable,
    }
}

#[async_trait]
impl VaultSetup for OpenBaoVaultSetup {
    fn configured(&self) -> bool {
        true
    }

    // No `err`: `record_failure` marks the span failed with the cause, not
    // just the port's "unavailable".
    #[tracing::instrument(skip_all, name = "passwords.vault.provision", fields(team_id = %team.0, outcome = tracing::field::Empty, piece = tracing::field::Empty, created_count = tracing::field::Empty, created_pieces = tracing::field::Empty, error.type = tracing::field::Empty, openbao.operation = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    async fn provision(&self, team: TeamId, deadline: Duration) -> Result<Provisioned, SetupError> {
        let deadline = Instant::now() + deadline;
        let span = tracing::Span::current();
        let result = tokio::time::timeout_at(deadline, self.run(team, deadline))
            .await
            .unwrap_or(Err(Failure::DeadlineExceeded));
        match result {
            Ok(created) => {
                let pieces = created
                    .iter()
                    .map(|piece| piece.as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                span.record("outcome", "ready");
                span.record("created_count", created.len());
                span.record("created_pieces", pieces);
                Ok(Provisioned {
                    created: !created.is_empty(),
                })
            }
            Err(failure) => {
                record_failure(&failure);
                Err(failure.into())
            }
        }
    }

    #[tracing::instrument(skip_all, name = "passwords.vault.namespace_exists", fields(team_id = %team.0, outcome = tracing::field::Empty, error.type = tracing::field::Empty, openbao.operation = tracing::field::Empty, openbao.reason = tracing::field::Empty, http.response.status_code = tracing::field::Empty))]
    async fn namespace_exists(&self, team: TeamId) -> Result<bool, SetupError> {
        let audit = audit_id();
        let check = async {
            let namespace = format!("team-{}", team.0);
            let (session, cache_hit, generation) = self.acquire_session(&audit, None).await?;
            let state = match self.namespace_state(&session, &namespace, &audit).await {
                Err(error) if error.cause() == Cause::Authentication && cache_hit => {
                    let (session, _, _) = self.acquire_session(&audit, Some(generation)).await?;
                    self.namespace_state(&session, &namespace, &audit).await?
                }
                result => result?,
            };
            match state {
                NamespaceState::Missing => Ok(false),
                NamespaceState::Ready => Ok(true),
                NamespaceState::Busy => Err(Failure::NamespaceBusy),
            }
        };
        let span = tracing::Span::current();
        match check.await {
            Ok(exists) => {
                span.record("outcome", if exists { "present" } else { "absent" });
                Ok(exists)
            }
            Err(failure) => {
                record_failure(&failure);
                Err(failure.into())
            }
        }
    }
}

#[cfg(test)]
mod test;

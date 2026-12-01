//! Create-only team vault provisioning. A port of `TeamSetup.run` in
//! `infra/openbao/openbao_provisioning.py` (`overwrite=False`): it creates
//! what is missing, verifies what exists, never replaces or deletes, and is
//! safe for any number of concurrent callers.
use super::{
    models::*,
    ports::{AdminError, Clock, TeamVaults, VaultAdmin, VaultAdminLogin},
    spec::TeamVaultSpec,
};
use async_trait::async_trait;
use std::{
    future::Future,
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

/// Backoff between re-reads of a racing piece: `min(50 ms * 2^n, 500 ms)`.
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

const PASSWORDS_MOUNT: &str = "passwords";
const TOTP_MOUNT: &str = "totp";
const MACRO_AUTH: &str = "macro";

/// Provisions and inspects team vaults through one provisioner identity.
pub struct TeamVaultProvisioner<Login, Time> {
    login: Login,
    clock: Time,
    spec: TeamVaultSpec,
}

impl<Login, Time> TeamVaultProvisioner<Login, Time>
where
    Login: VaultAdminLogin,
    Time: Clock,
{
    /// A provisioner writing `spec` through `login`'s sessions.
    pub fn new(login: Login, clock: Time, spec: TeamVaultSpec) -> Self {
        Self { login, clock, spec }
    }

    async fn run(
        &self,
        team: TeamId,
        deadline: Option<Instant>,
    ) -> (Result<Finish, ProvisionError>, Counters) {
        let admin = match self.login.login().await {
            Ok(admin) => admin,
            Err(error) => return (Err(unavailable(None, error)), Counters::default()),
        };
        let run = Run {
            admin: &admin,
            clock: &self.clock,
            spec: &self.spec,
            team,
            namespace: Namespace::of(team),
            deadline,
            created: Mutex::default(),
            race_retries: AtomicU32::default(),
            initializing_retries: AtomicU32::default(),
        };
        let result = run.run().await;
        (result, run.counters())
    }
}

#[async_trait]
impl<Login, Time> TeamVaults for TeamVaultProvisioner<Login, Time>
where
    Login: VaultAdminLogin,
    Time: Clock,
{
    #[tracing::instrument(
        skip_all,
        err(level = tracing::Level::WARN),
        name = "openbao_provisioner.provision_team",
        fields(
            team_id = %team.0,
            budget_ms = budget.as_millis(),
            outcome = tracing::field::Empty,
            created = tracing::field::Empty,
            created_pieces = tracing::field::Empty,
            namespace_created = tracing::field::Empty,
            incompatible_piece = tracing::field::Empty,
            race_retries = tracing::field::Empty,
            initializing_retries = tracing::field::Empty,
        )
    )]
    async fn provision(
        &self,
        team: TeamId,
        budget: Duration,
    ) -> Result<Provisioned, ProvisionError> {
        let deadline = self.clock.now() + budget;
        let (result, counters) = self.run(team, Some(deadline)).await;
        let span = tracing::Span::current();
        counters.record(&span);
        let result = match result {
            Ok(Finish::Ready) => Ok(Provisioned {
                created: counters.created,
            }),
            // Applying never stops early at "absent" or "partial".
            Ok(Finish::Absent | Finish::Partial) => {
                Err(ProvisionError::Unavailable(UnavailableCause::Vault))
            }
            Err(error) => Err(error),
        };
        span.record(
            "outcome",
            match &result {
                Ok(_) => "ready",
                Err(error) => error_outcome(&span, error),
            },
        );
        result
    }

    #[tracing::instrument(
        skip_all,
        err(level = tracing::Level::WARN),
        name = "openbao_provisioner.inspect_team",
        fields(
            team_id = %team.0,
            outcome = tracing::field::Empty,
            incompatible_piece = tracing::field::Empty,
        )
    )]
    async fn inspect(&self, team: TeamId) -> Result<Readiness, ProvisionError> {
        let (result, _) = self.run(team, None).await;
        let span = tracing::Span::current();
        let result = match result {
            Ok(Finish::Absent) => Ok(Readiness::Absent),
            Ok(Finish::Partial) => Ok(Readiness::Partial),
            Ok(Finish::Ready) => Ok(Readiness::Ready),
            Err(ProvisionError::Incompatible(piece)) => Ok(Readiness::Incompatible(piece)),
            Err(error) => Err(error),
        };
        span.record(
            "outcome",
            match &result {
                Ok(Readiness::Absent) => "absent",
                Ok(Readiness::Partial) => "partial",
                Ok(Readiness::Ready) => "ready",
                Ok(Readiness::Incompatible(piece)) => {
                    span.record("incompatible_piece", piece.as_str());
                    "incompatible"
                }
                Err(error) => error_outcome(&span, error),
            },
        );
        result
    }
}

fn error_outcome(span: &tracing::Span, error: &ProvisionError) -> &'static str {
    match error {
        ProvisionError::Incompatible(piece) => {
            span.record("incompatible_piece", piece.as_str());
            "incompatible"
        }
        ProvisionError::DeadlinePassed => "deadline_passed",
        ProvisionError::NamespaceBusy => "busy",
        ProvisionError::Unavailable(_) => "unavailable",
    }
}

/// Where a run stopped. Only a read-only run stops before `Ready`.
#[derive(Debug, PartialEq, Eq)]
enum Finish {
    Absent,
    Partial,
    Ready,
}

/// A piece as a re-read after a failed write finds it.
enum Found {
    Missing,
    Matches,
    Differs,
}

impl Found {
    fn of<Stored>(found: Option<Stored>, matches: impl Fn(&Stored) -> bool) -> Self {
        match found {
            None => Self::Missing,
            Some(found) if matches(&found) => Self::Matches,
            Some(_) => Self::Differs,
        }
    }
}

/// One piece's outcome.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// It exists and matches.
    Matches,
    /// This call wrote it.
    Created,
    /// A concurrent caller wrote the same thing first.
    Kept,
    /// It is missing and this run is read-only.
    Missing,
}

#[derive(Default)]
struct Counters {
    created: Vec<Piece>,
    race_retries: u32,
    initializing_retries: u32,
}

impl Counters {
    fn record(&self, span: &tracing::Span) {
        span.record("created", !self.created.is_empty());
        span.record("created_pieces", self.created.len());
        span.record(
            "namespace_created",
            self.created.contains(&Piece::Namespace),
        );
        span.record("race_retries", self.race_retries);
        span.record("initializing_retries", self.initializing_retries);
        for piece in &self.created {
            tracing::info!(piece = piece.as_str(), "created team vault piece");
        }
    }
}

/// One team's provisioning or inspection with one vault session.
struct Run<'a, Admin, Time> {
    admin: &'a Admin,
    clock: &'a Time,
    spec: &'a TeamVaultSpec,
    team: TeamId,
    namespace: Namespace,
    /// `Some` applies changes; `None` only reads.
    deadline: Option<Instant>,
    created: Mutex<Vec<Piece>>,
    race_retries: AtomicU32,
    initializing_retries: AtomicU32,
}

impl<Admin, Time> Run<'_, Admin, Time>
where
    Admin: VaultAdmin,
    Time: Clock,
{
    fn applies(&self) -> bool {
        self.deadline.is_some()
    }

    fn counters(&self) -> Counters {
        Counters {
            created: self.created.lock().map(|c| c.clone()).unwrap_or_default(),
            race_retries: self.race_retries.load(Ordering::Relaxed),
            initializing_retries: self.initializing_retries.load(Ordering::Relaxed),
        }
    }

    /// Notes a created piece; true when a read-only run found it missing.
    fn stops(&self, piece: Piece, step: Step) -> bool {
        if step == Step::Created {
            self.created(piece);
        }
        step == Step::Missing
    }

    fn created(&self, piece: Piece) {
        if let Ok(mut created) = self.created.lock() {
            created.push(piece);
        }
    }

    async fn run(&self) -> Result<Finish, ProvisionError> {
        let admin = self.admin;
        let namespace = &self.namespace;
        if self.applies()
            && !admin
                .audit_redacts()
                .await
                .map_err(|e| unavailable(None, e))?
        {
            tracing::error!("the vault's passwords audit device must exist and redact values");
            return Err(ProvisionError::Unavailable(
                UnavailableCause::AuditNotRedacting,
            ));
        }

        // Applying checks the bootstrap before writing anything; a read-only
        // run needs the trust only once it reaches the JWT config.
        let trust = match self.applies() {
            true => Some(self.service_trust().await?),
            false => None,
        };

        let state = self
            .read(Piece::Namespace, false, || admin.namespace(namespace))
            .await?;
        match state {
            NamespaceState::Tainted if !self.applies() => {
                return Err(ProvisionError::NamespaceBusy);
            }
            // A lifecycle role alone is not a vault: purge has nothing to erase.
            NamespaceState::Missing if !self.applies() => return Ok(Finish::Absent),
            _ => {}
        }

        // The lifecycle role comes first, so any namespace that exists can
        // always be erased by the document storage service's purge.
        let lifecycle = self.spec.lifecycle_role(self.team);
        let step = self
            .piece(
                Piece::LifecycleRole,
                || admin.lifecycle_role(namespace),
                |found: &StoredJwtRole| role_matches(found, &lifecycle),
                || admin.write_lifecycle_role(namespace, &lifecycle),
            )
            .await?;
        if self.stops(Piece::LifecycleRole, step) {
            return Ok(Finish::Partial);
        }
        // A namespace another caller is still creating reads as tainted: wait for it.
        if state != NamespaceState::Ready && self.create_namespace().await? {
            self.created(Piece::Namespace);
        }

        if self.mounts().await? == Step::Missing
            || self.kv_config().await? == Step::Missing
            || self.macro_auth().await? == Step::Missing
        {
            return Ok(Finish::Partial);
        }

        let trust = match trust {
            Some(trust) => trust,
            None => self.service_trust().await?,
        };
        let trust = ServiceTrust {
            public_keys: trust
                .public_keys
                .iter()
                .map(|key| pem(key).to_owned())
                .collect(),
            ..trust
        };
        let step = self
            .piece(
                Piece::JwtConfig,
                || admin.jwt_config(namespace),
                |found: &StoredJwtConfig| config_matches(found, &trust),
                || admin.write_jwt_config(namespace, &trust),
            )
            .await?;
        if self.stops(Piece::JwtConfig, step) {
            return Ok(Finish::Partial);
        }
        let policy = self.spec.service_policy.as_str();
        let step = self
            .piece(
                Piece::ServicePolicy,
                || admin.service_policy(namespace),
                |found: &String| found == policy,
                || admin.write_service_policy(namespace, policy),
            )
            .await?;
        if self.stops(Piece::ServicePolicy, step) {
            return Ok(Finish::Partial);
        }
        let role = self.spec.service_role(self.team);
        let step = self
            .piece(
                Piece::ServiceRole,
                || admin.service_role(namespace),
                |found: &StoredJwtRole| role_matches(found, &role),
                || admin.write_service_role(namespace, &role),
            )
            .await?;
        if self.stops(Piece::ServiceRole, step) {
            return Ok(Finish::Partial);
        }
        Ok(Finish::Ready)
    }

    /// What every namespace's service login must trust: what the root
    /// lifecycle mount was bootstrapped with. One source, so a key rotation
    /// needs no provisioner config change.
    async fn service_trust(&self) -> Result<ServiceTrust, ProvisionError> {
        let admin = self.admin;
        self.read(Piece::JwtConfig, false, || admin.service_trust())
            .await?
            .ok_or(ProvisionError::Unavailable(
                UnavailableCause::NotBootstrapped,
            ))
    }

    /// Creates the namespace unless it appears first; true when this call created it.
    async fn create_namespace(&self) -> Result<bool, ProvisionError> {
        let admin = self.admin;
        let namespace = &self.namespace;
        for delay in RETRY_DELAYS {
            match self
                .read(Piece::Namespace, false, || admin.namespace(namespace))
                .await?
            {
                NamespaceState::Ready => return Ok(false),
                NamespaceState::Missing => {
                    // The deadline gates only this create: every later step is
                    // create-only and resumable, so it may run past it.
                    if self
                        .deadline
                        .is_some_and(|deadline| self.clock.now() >= deadline)
                    {
                        return Err(ProvisionError::DeadlinePassed);
                    }
                    match admin
                        .create_namespace(namespace)
                        .await
                        .map_err(|error| unavailable(Some(Piece::Namespace), error))?
                    {
                        NamespaceCreate::Created => return Ok(true),
                        NamespaceCreate::Racing => self.race(),
                    }
                }
                NamespaceState::Tainted => self.race(),
            }
            self.clock.sleep(delay).await;
        }
        Err(ProvisionError::NamespaceBusy)
    }

    fn race(&self) {
        self.race_retries.fetch_add(1, Ordering::Relaxed);
    }

    async fn mounts(&self) -> Result<Step, ProvisionError> {
        let admin = self.admin;
        let namespace = &self.namespace;
        let engines = [
            (
                PASSWORDS_MOUNT,
                Piece::PasswordsMount,
                Engine {
                    kind: "kv".into(),
                    options: [("version".to_owned(), "2".to_owned())].into(),
                },
            ),
            (
                TOTP_MOUNT,
                Piece::TotpMount,
                Engine {
                    kind: "totp".into(),
                    options: Default::default(),
                },
            ),
        ];
        let mounted = self
            .read(Piece::PasswordsMount, false, || admin.mounts(namespace))
            .await?;
        let mut missing = false;
        for (path, piece, engine) in &engines {
            match mounted.get(*path) {
                Some(existing) if !engine_matches(existing, engine) => {
                    return Err(ProvisionError::Incompatible(*piece));
                }
                Some(_) => {}
                None => {
                    missing = true;
                    if self.applies()
                        && admin
                            .enable_mount(namespace, path, engine)
                            .await
                            .map_err(|error| unavailable(Some(*piece), error))?
                            == Enable::Enabled
                    {
                        self.created(*piece);
                    }
                }
            }
        }
        if !missing {
            return Ok(Step::Matches);
        }
        if !self.applies() {
            return Ok(Step::Missing);
        }
        // Re-read: a concurrent caller may have won, with a different engine.
        let mounted = self
            .read(Piece::PasswordsMount, false, || admin.mounts(namespace))
            .await?;
        for (path, piece, engine) in &engines {
            if !mounted
                .get(*path)
                .is_some_and(|existing| engine_matches(existing, engine))
            {
                return Err(ProvisionError::Incompatible(*piece));
            }
        }
        Ok(Step::Created)
    }

    async fn kv_config(&self) -> Result<Step, ProvisionError> {
        let admin = self.admin;
        let namespace = &self.namespace;
        let expected = self.spec.kv_config;
        // A mount another caller just enabled may still be initializing.
        let found = self
            .read(Piece::KvConfig, true, || admin.kv_config(namespace))
            .await?;
        match kv_state(found, expected) {
            KvState::Matches => Ok(Step::Matches),
            KvState::Differs => Err(ProvisionError::Incompatible(Piece::KvConfig)),
            KvState::Unset if !self.applies() => Ok(Step::Missing),
            KvState::Unset => {
                let wrote = self
                    .write(
                        Piece::KvConfig,
                        true,
                        || admin.write_kv_config(namespace, expected),
                        || async move {
                            admin.kv_config(namespace).await.map(|found| {
                                match kv_state(found, expected) {
                                    KvState::Unset => Found::Missing,
                                    KvState::Matches => Found::Matches,
                                    KvState::Differs => Found::Differs,
                                }
                            })
                        },
                    )
                    .await?;
                if wrote {
                    self.created(Piece::KvConfig);
                }
                Ok(Step::Created)
            }
        }
    }

    async fn macro_auth(&self) -> Result<Step, ProvisionError> {
        let admin = self.admin;
        let namespace = &self.namespace;
        let methods = self
            .read(Piece::MacroAuth, false, || admin.auth_methods(namespace))
            .await?;
        match methods.get(MACRO_AUTH).map(String::as_str) {
            Some("jwt") => Ok(Step::Matches),
            Some(_) => Err(ProvisionError::Incompatible(Piece::MacroAuth)),
            None if !self.applies() => Ok(Step::Missing),
            None => match admin
                .enable_macro_auth(namespace)
                .await
                .map_err(|error| unavailable(Some(Piece::MacroAuth), error))?
            {
                Enable::Enabled => {
                    self.created(Piece::MacroAuth);
                    Ok(Step::Created)
                }
                Enable::AlreadyInUse => {
                    let methods = self
                        .read(Piece::MacroAuth, false, || admin.auth_methods(namespace))
                        .await?;
                    if methods.get(MACRO_AUTH).map(String::as_str) == Some("jwt") {
                        Ok(Step::Kept)
                    } else {
                        Err(ProvisionError::Incompatible(Piece::MacroAuth))
                    }
                }
            },
        }
    }

    /// Create-if-missing one role, config, or policy; an existing one must match.
    async fn piece<Stored, Read, ReadFuture, Write, WriteFuture>(
        &self,
        piece: Piece,
        read: Read,
        matches: impl Fn(&Stored) -> bool + Sync,
        write: Write,
    ) -> Result<Step, ProvisionError>
    where
        Read: Fn() -> ReadFuture + Sync,
        ReadFuture: Future<Output = Result<Option<Stored>, AdminError>> + Send,
        Write: Fn() -> WriteFuture + Sync,
        WriteFuture: Future<Output = Result<(), AdminError>> + Send,
        Stored: Send,
    {
        match self.read(piece, false, &read).await? {
            Some(found) if matches(&found) => Ok(Step::Matches),
            Some(_) => Err(ProvisionError::Incompatible(piece)),
            None if !self.applies() => Ok(Step::Missing),
            None => {
                let wrote = self
                    .write(piece, false, &write, || async {
                        read().await.map(|found| Found::of(found, &matches))
                    })
                    .await?;
                Ok(if wrote { Step::Created } else { Step::Kept })
            }
        }
    }

    /// Reads, retrying a vault failure (and, when asked, an initializing engine).
    async fn read<Output, Read, ReadFuture>(
        &self,
        piece: Piece,
        retry_initializing: bool,
        read: Read,
    ) -> Result<Output, ProvisionError>
    where
        Read: Fn() -> ReadFuture,
        ReadFuture: Future<Output = Result<Output, AdminError>>,
    {
        let mut last = AdminError::Unavailable;
        for delay in RETRY_DELAYS {
            match read().await {
                Ok(found) => return Ok(found),
                Err(AdminError::Unavailable) => last = AdminError::Unavailable,
                Err(AdminError::Initializing) if retry_initializing => {
                    self.initializing_retries.fetch_add(1, Ordering::Relaxed);
                    last = AdminError::Initializing;
                }
                Err(error) => return Err(unavailable(Some(piece), error)),
            }
            self.clock.sleep(delay).await;
        }
        Err(unavailable(Some(piece), last))
    }

    /// Writes one piece; false when a concurrent caller's identical write won.
    ///
    /// Concurrent writes to one path can fail with a 5xx ("transaction commit
    /// failed"), and a just-mounted KV engine answers 400 while it starts.
    /// Either way, re-read: a match means done, a different value is someone
    /// else's and is never overwritten, and a missing one is written again
    /// within the bound. A denial is never retried.
    async fn write<Write, WriteFuture, Reread, RereadFuture>(
        &self,
        piece: Piece,
        retry_initializing: bool,
        write: Write,
        reread: Reread,
    ) -> Result<bool, ProvisionError>
    where
        Write: Fn() -> WriteFuture,
        WriteFuture: Future<Output = Result<(), AdminError>>,
        Reread: Fn() -> RereadFuture,
        RereadFuture: Future<Output = Result<Found, AdminError>>,
    {
        let mut last = AdminError::Unavailable;
        for delay in RETRY_DELAYS {
            match write().await {
                Ok(()) => return Ok(true),
                Err(AdminError::Unavailable) => last = AdminError::Unavailable,
                Err(AdminError::Initializing) if retry_initializing => {
                    self.initializing_retries.fetch_add(1, Ordering::Relaxed);
                    last = AdminError::Initializing;
                }
                Err(error) => return Err(unavailable(Some(piece), error)),
            }
            match self.read(piece, retry_initializing, &reread).await? {
                Found::Matches => return Ok(false),
                Found::Differs => return Err(ProvisionError::Incompatible(piece)),
                Found::Missing => {}
            }
            self.clock.sleep(delay).await;
        }
        Err(unavailable(Some(piece), last))
    }
}

/// Maps a vault failure. A denial means the rendered provisioner policy no
/// longer allows what the spec says to write: an operator alarm.
fn unavailable(piece: Option<Piece>, error: AdminError) -> ProvisionError {
    ProvisionError::Unavailable(match error {
        AdminError::Forbidden => {
            tracing::error!(
                piece = piece.map(Piece::as_str),
                "the vault denied the provisioner: its policy differs from the team vault spec"
            );
            UnavailableCause::Forbidden
        }
        AdminError::Signer => UnavailableCause::Signer,
        AdminError::LoginRefused => {
            tracing::error!(
                "the vault refused the provisioner's login: check its issuer, its KMS key, \
                 and that bootstrap_root ran with them"
            );
            UnavailableCause::LoginRefused
        }
        AdminError::Unavailable | AdminError::Initializing | AdminError::Rejected => {
            UnavailableCause::Vault
        }
    })
}

/// OpenBao stores PEMs without the trailing newline; compare and send them that way.
fn pem(key: &str) -> &str {
    key.trim()
}

fn engine_matches(existing: &Engine, expected: &Engine) -> bool {
    existing.kind == expected.kind
        && (expected.kind != "kv"
            || existing.options.get("version") == expected.options.get("version"))
}

#[derive(Debug, PartialEq, Eq)]
enum KvState {
    Unset,
    Matches,
    Differs,
}

fn kv_state(found: Option<KvConfig>, expected: KvConfig) -> KvState {
    match found {
        Some(KvConfig {
            max_versions: 0,
            cas_required: false,
        }) => KvState::Unset,
        Some(found) if found == expected => KvState::Matches,
        _ => KvState::Differs,
    }
}

fn config_matches(found: &StoredJwtConfig, expected: &ServiceTrust) -> bool {
    !found.uses_discovery
        && found
            .trust
            .public_keys
            .iter()
            .map(|key| pem(key))
            .eq(expected.public_keys.iter().map(|key| pem(key)))
        && found.trust.issuer == expected.issuer
        && found.trust.algorithms == expected.algorithms
}

fn role_matches(found: &StoredJwtRole, expected: &JwtRole) -> bool {
    found.token_period.is_zero()
        && found.token_num_uses == 0
        && found.token_bound_cidrs.is_empty()
        && &found.role == expected
}

#[cfg(test)]
mod fakes;
#[cfg(test)]
mod test;

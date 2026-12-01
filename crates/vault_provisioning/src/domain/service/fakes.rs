//! An in-memory vault with scripted faults, and a clock that only moves when slept.
use crate::domain::{
    models::*,
    ports::{AdminError, Clock, VaultAdmin, VaultAdminLogin},
};
use async_trait::async_trait;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Every vault call the provisioner can make.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Call {
    Audit,
    Trust,
    Namespace,
    CreateNamespace,
    LifecycleRole,
    WriteLifecycleRole,
    Mounts,
    EnableMount(&'static str),
    KvConfig,
    WriteKvConfig,
    AuthMethods,
    EnableMacroAuth,
    JwtConfig,
    WriteJwtConfig,
    ServicePolicy,
    WriteServicePolicy,
    ServiceRole,
    WriteServiceRole,
}

impl Call {
    fn writes(&self) -> bool {
        matches!(
            self,
            Self::CreateNamespace
                | Self::WriteLifecycleRole
                | Self::EnableMount(_)
                | Self::WriteKvConfig
                | Self::EnableMacroAuth
                | Self::WriteJwtConfig
                | Self::WriteServicePolicy
                | Self::WriteServiceRole
        )
    }
}

/// What a scripted call does instead of (or before) its normal behaviour.
pub enum Fault {
    /// Fail without applying.
    Fail(AdminError),
    /// Apply, then fail as if the response was lost.
    FailAfterApplying(AdminError),
    /// A concurrent caller changes the vault first; then the call runs normally.
    Before(Box<dyn FnOnce(&mut Vault) + Send>),
    /// A concurrent caller changes the vault instead; then the call fails.
    Instead(Box<dyn FnOnce(&mut Vault) + Send>, AdminError),
    /// `create_namespace` answers that another caller is creating it.
    Racing,
}

/// One team namespace's contents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Team {
    pub mounts: BTreeMap<String, Engine>,
    pub kv: Option<KvConfig>,
    pub auth: BTreeMap<String, String>,
    pub jwt: Option<StoredJwtConfig>,
    pub policy: Option<String>,
    pub role: Option<StoredJwtRole>,
}

/// The whole fake vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vault {
    pub audit_redacts: bool,
    pub trust: Option<ServiceTrust>,
    pub tainted: BTreeMap<String, bool>,
    pub lifecycle: BTreeMap<String, StoredJwtRole>,
    pub teams: BTreeMap<String, Team>,
}

#[derive(Clone)]
pub struct FakeVault {
    pub vault: Arc<Mutex<Vault>>,
    faults: Arc<Mutex<HashMap<Call, VecDeque<Fault>>>>,
    pub calls: Arc<Mutex<Vec<Call>>>,
    pub login_error: Option<AdminError>,
}

pub fn trust() -> ServiceTrust {
    ServiceTrust {
        public_keys: vec![
            "-----BEGIN PUBLIC KEY-----\nsynthetic\n-----END PUBLIC KEY-----\n".into(),
        ],
        issuer: "macro-test-passwords".into(),
        algorithms: vec!["ES256".into()],
    }
}

pub fn stored(role: JwtRole) -> StoredJwtRole {
    StoredJwtRole {
        role,
        token_period: Duration::ZERO,
        token_num_uses: 0,
        token_bound_cidrs: Vec::new(),
    }
}

impl FakeVault {
    /// A bootstrapped vault with no teams.
    pub fn new() -> Self {
        Self {
            vault: Arc::new(Mutex::new(Vault {
                audit_redacts: true,
                trust: Some(trust()),
                tainted: BTreeMap::new(),
                lifecycle: BTreeMap::new(),
                teams: BTreeMap::new(),
            })),
            faults: Arc::default(),
            calls: Arc::default(),
            login_error: None,
        }
    }

    pub fn fault(&self, call: Call, fault: Fault) {
        self.faults
            .lock()
            .unwrap()
            .entry(call)
            .or_default()
            .push_back(fault);
    }

    pub fn snapshot(&self) -> Vault {
        self.vault.lock().unwrap().clone()
    }

    pub fn change(&self, change: impl FnOnce(&mut Vault)) {
        change(&mut self.vault.lock().unwrap());
    }

    pub fn writes(&self) -> Vec<Call> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|call| call.writes())
            .cloned()
            .collect()
    }

    /// Runs `call` against the vault, honouring the next scripted fault.
    fn call<Output>(
        &self,
        call: Call,
        operation: impl FnOnce(&mut Vault) -> Result<Output, AdminError>,
    ) -> Result<Output, AdminError> {
        self.calls.lock().unwrap().push(call.clone());
        let fault = self
            .faults
            .lock()
            .unwrap()
            .get_mut(&call)
            .and_then(VecDeque::pop_front);
        let mut vault = self.vault.lock().unwrap();
        match fault {
            None => operation(&mut vault),
            Some(Fault::Fail(error)) => Err(error),
            Some(Fault::FailAfterApplying(error)) => operation(&mut vault).and(Err(error)),
            Some(Fault::Before(change)) => {
                change(&mut vault);
                operation(&mut vault)
            }
            Some(Fault::Instead(change, error)) => {
                change(&mut vault);
                Err(error)
            }
            Some(Fault::Racing) => panic!("Racing only scripts create_namespace"),
        }
    }

    fn team<Output>(
        &self,
        call: Call,
        namespace: &Namespace,
        operation: impl FnOnce(&mut Team) -> Output,
    ) -> Result<Output, AdminError> {
        self.call(call, |vault| {
            vault
                .teams
                .get_mut(namespace.as_str())
                .map(operation)
                .ok_or(AdminError::Rejected)
        })
    }
}

#[async_trait]
impl VaultAdminLogin for FakeVault {
    type Admin = FakeVault;

    async fn login(&self) -> Result<FakeVault, AdminError> {
        match self.login_error {
            Some(error) => Err(error),
            None => Ok(self.clone()),
        }
    }
}

#[async_trait]
impl VaultAdmin for FakeVault {
    async fn audit_redacts(&self) -> Result<bool, AdminError> {
        self.call(Call::Audit, |vault| Ok(vault.audit_redacts))
    }

    async fn service_trust(&self) -> Result<Option<ServiceTrust>, AdminError> {
        self.call(Call::Trust, |vault| Ok(vault.trust.clone()))
    }

    async fn namespace(&self, namespace: &Namespace) -> Result<NamespaceState, AdminError> {
        self.call(Call::Namespace, |vault| {
            Ok(match vault.tainted.get(namespace.as_str()) {
                Some(true) => NamespaceState::Tainted,
                Some(false) => NamespaceState::Ready,
                None => NamespaceState::Missing,
            })
        })
    }

    async fn create_namespace(&self, namespace: &Namespace) -> Result<NamespaceCreate, AdminError> {
        let racing = {
            let mut faults = self.faults.lock().unwrap();
            let queue = faults.entry(Call::CreateNamespace).or_default();
            if matches!(queue.front(), Some(Fault::Racing)) {
                queue.pop_front();
                true
            } else {
                false
            }
        };
        if racing {
            self.calls.lock().unwrap().push(Call::CreateNamespace);
            return Ok(NamespaceCreate::Racing);
        }
        self.call(Call::CreateNamespace, |vault| {
            vault
                .tainted
                .entry(namespace.as_str().into())
                .or_insert(false);
            vault.teams.entry(namespace.as_str().into()).or_default();
            Ok(NamespaceCreate::Created)
        })
    }

    async fn lifecycle_role(
        &self,
        namespace: &Namespace,
    ) -> Result<Option<StoredJwtRole>, AdminError> {
        self.call(Call::LifecycleRole, |vault| {
            Ok(vault.lifecycle.get(namespace.as_str()).cloned())
        })
    }

    async fn write_lifecycle_role(
        &self,
        namespace: &Namespace,
        role: &JwtRole,
    ) -> Result<(), AdminError> {
        self.call(Call::WriteLifecycleRole, |vault| {
            vault
                .lifecycle
                .insert(namespace.as_str().into(), stored(role.clone()));
            Ok(())
        })
    }

    async fn mounts(&self, namespace: &Namespace) -> Result<BTreeMap<String, Engine>, AdminError> {
        self.team(Call::Mounts, namespace, |team| team.mounts.clone())
    }

    async fn enable_mount(
        &self,
        namespace: &Namespace,
        path: &str,
        engine: &Engine,
    ) -> Result<Enable, AdminError> {
        let call = Call::EnableMount(if path == "passwords" {
            "passwords"
        } else {
            "totp"
        });
        self.team(call, namespace, |team| {
            if team.mounts.contains_key(path) {
                return Enable::AlreadyInUse;
            }
            team.mounts.insert(path.into(), engine.clone());
            if engine.kind == "kv" {
                team.kv = Some(KvConfig {
                    max_versions: 0,
                    cas_required: false,
                });
            }
            Enable::Enabled
        })
    }

    async fn kv_config(&self, namespace: &Namespace) -> Result<Option<KvConfig>, AdminError> {
        self.team(Call::KvConfig, namespace, |team| team.kv)
    }

    async fn write_kv_config(
        &self,
        namespace: &Namespace,
        config: KvConfig,
    ) -> Result<(), AdminError> {
        self.team(Call::WriteKvConfig, namespace, |team| {
            team.kv = Some(config)
        })
    }

    async fn auth_methods(
        &self,
        namespace: &Namespace,
    ) -> Result<BTreeMap<String, String>, AdminError> {
        self.team(Call::AuthMethods, namespace, |team| team.auth.clone())
    }

    async fn enable_macro_auth(&self, namespace: &Namespace) -> Result<Enable, AdminError> {
        self.team(Call::EnableMacroAuth, namespace, |team| {
            if team.auth.contains_key("macro") {
                return Enable::AlreadyInUse;
            }
            team.auth.insert("macro".into(), "jwt".into());
            Enable::Enabled
        })
    }

    async fn jwt_config(
        &self,
        namespace: &Namespace,
    ) -> Result<Option<StoredJwtConfig>, AdminError> {
        self.team(Call::JwtConfig, namespace, |team| team.jwt.clone())
    }

    async fn write_jwt_config(
        &self,
        namespace: &Namespace,
        trust: &ServiceTrust,
    ) -> Result<(), AdminError> {
        self.team(Call::WriteJwtConfig, namespace, |team| {
            team.jwt = Some(StoredJwtConfig {
                trust: trust.clone(),
                uses_discovery: false,
            });
        })
    }

    async fn service_policy(&self, namespace: &Namespace) -> Result<Option<String>, AdminError> {
        self.team(Call::ServicePolicy, namespace, |team| team.policy.clone())
    }

    async fn write_service_policy(
        &self,
        namespace: &Namespace,
        policy: &str,
    ) -> Result<(), AdminError> {
        self.team(Call::WriteServicePolicy, namespace, |team| {
            team.policy = Some(policy.into());
        })
    }

    async fn service_role(
        &self,
        namespace: &Namespace,
    ) -> Result<Option<StoredJwtRole>, AdminError> {
        self.team(Call::ServiceRole, namespace, |team| team.role.clone())
    }

    async fn write_service_role(
        &self,
        namespace: &Namespace,
        role: &JwtRole,
    ) -> Result<(), AdminError> {
        self.team(Call::WriteServiceRole, namespace, |team| {
            team.role = Some(stored(role.clone()));
        })
    }
}

/// A clock that moves only when slept.
pub struct FakeClock {
    pub now: Mutex<Instant>,
    pub slept: Mutex<Duration>,
}

impl FakeClock {
    pub fn new() -> Self {
        Self {
            now: Mutex::new(Instant::now()),
            slept: Mutex::new(Duration::ZERO),
        }
    }
}

#[async_trait]
impl Clock for FakeClock {
    fn now(&self) -> Instant {
        *self.now.lock().unwrap()
    }

    async fn sleep(&self, duration: Duration) {
        *self.now.lock().unwrap() += duration;
        *self.slept.lock().unwrap() += duration;
    }
}

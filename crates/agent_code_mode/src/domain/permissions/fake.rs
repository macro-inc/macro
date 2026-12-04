//! In-memory [`MethodCatalog`] and [`AgentPolicies`] for tests. The policy
//! fake resolves the way the contract says the real one does: session method
//! entry > policy method > policy entity × kind > policy kind > allow;
//! unknown methods deny.

use super::{
    AgentPolicies, Effective, Kind, Level, MethodCatalog, MethodInfo, MethodKey, PermissionState,
    PermissionsError, PolicyEntry, PolicyId, PolicyView, Resolved, SetBy, Target,
};
use agent_session::domain::model::AgentSessionId;
use async_trait::async_trait;
use bot_id::BotId;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// The fallback for anything no entry covers.
const FALLBACK: PermissionState = PermissionState::Allow;

/// A catalog built from a list of methods.
#[derive(Default)]
pub(crate) struct FakeCatalog {
    methods: Vec<MethodInfo>,
}

impl FakeCatalog {
    /// A small catalog: tasks (read, write, delete), email (read, send) and
    /// documents (read, write).
    pub(crate) fn sample() -> Self {
        let mut catalog = Self::default();
        for (method, entity, label, kind) in [
            ("tasks.list", "tasks", "Tasks", Kind::Read),
            ("tasks.byId", "tasks", "Tasks", Kind::Read),
            ("tasks.create", "tasks", "Tasks", Kind::Write),
            ("Task.rename", "tasks", "Tasks", Kind::Write),
            ("Task.delete", "tasks", "Tasks", Kind::Delete),
            ("email.search", "email", "Email", Kind::Read),
            ("email.send", "email", "Email", Kind::Send),
            ("Draft.send", "email", "Email", Kind::Send),
            ("documents.byId", "documents", "Documents", Kind::Read),
            ("Document.rename", "documents", "Documents", Kind::Write),
        ] {
            catalog = catalog.with(method, entity, label, kind);
        }
        catalog
    }

    /// Add one method.
    pub(crate) fn with(mut self, method: &str, entity: &str, label: &str, kind: Kind) -> Self {
        self.methods.push(MethodInfo {
            method: method.into(),
            entity: entity.to_owned(),
            entity_label: label.to_owned(),
            kind,
            summary: format!("{method} summary"),
        });
        self
    }
}

impl MethodCatalog for FakeCatalog {
    fn describe(&self, method: &MethodKey) -> Option<MethodInfo> {
        self.methods.iter().find(|m| &m.method == method).cloned()
    }

    fn entity_label(&self, entity: &str) -> Option<String> {
        self.methods
            .iter()
            .find(|m| m.entity == entity)
            .map(|m| m.entity_label.clone())
    }

    fn methods(&self, target: &Target) -> Vec<MethodInfo> {
        self.methods
            .iter()
            .filter(|m| match target {
                Target::Kind { kind } => m.kind == *kind,
                Target::EntityKind { entity, kind } => &m.entity == entity && m.kind == *kind,
                Target::Method { method } => &m.method == method,
            })
            .cloned()
            .collect()
    }
}

#[derive(Default)]
struct State {
    /// Each (user, agent)'s policy; created empty on first use.
    agents: HashMap<(String, BotId), PolicyId>,
    policies: HashMap<PolicyId, BTreeMap<Target, (PermissionState, SetBy)>>,
    sessions: HashMap<(AgentSessionId, MethodKey), PermissionState>,
}

impl State {
    fn policy(&mut self, user: &MacroUserIdStr<'static>, agent: BotId) -> PolicyId {
        let id = *self
            .agents
            .entry((user.as_ref().to_owned(), agent))
            .or_insert_with(|| PolicyId(Uuid::now_v7()));
        self.policies.entry(id).or_default();
        id
    }

    fn view(&self, policy: PolicyId) -> PolicyView {
        PolicyView {
            policy_id: policy,
            entries: self
                .policies
                .get(&policy)
                .into_iter()
                .flatten()
                .map(|(target, (state, set_by))| PolicyEntry {
                    target: target.clone(),
                    state: *state,
                    set_by: *set_by,
                })
                .collect(),
        }
    }

    /// The most specific entry covering `target`, below the session.
    fn policy_state(
        &self,
        catalog: &dyn MethodCatalog,
        policy: PolicyId,
        target: &Target,
    ) -> (PermissionState, Level) {
        let entries = self.policies.get(&policy);
        let entry = |t: &Target| entries.and_then(|e| e.get(t)).map(|(state, _)| *state);
        let (entity, kind) = match target {
            Target::Kind { kind } => (None, *kind),
            Target::EntityKind { entity, kind } => (Some(entity.clone()), *kind),
            Target::Method { method } => {
                let Some(info) = catalog.describe(method) else {
                    return (PermissionState::Deny, Level::Unknown);
                };
                if let Some(state) = entry(target) {
                    return (state, Level::Method);
                }
                (Some(info.entity), info.kind)
            }
        };
        if let Some(entity) = entity
            && let Some(state) = entry(&Target::EntityKind { entity, kind })
        {
            return (state, Level::EntityKind);
        }
        if let Some(state) = entry(&Target::Kind { kind }) {
            return (state, Level::Kind);
        }
        (FALLBACK, Level::Default)
    }

    fn effective(
        &self,
        catalog: &dyn MethodCatalog,
        policy: PolicyId,
        session: AgentSessionId,
        target: &Target,
    ) -> (PermissionState, Level) {
        if let Target::Method { method } = target
            && catalog.describe(method).is_some()
            && let Some(state) = self.sessions.get(&(session, method.clone()))
        {
            return (*state, Level::Session);
        }
        self.policy_state(catalog, policy, target)
    }
}

/// Policies kept in memory, with a switch to make every call fail.
pub(crate) struct FakePolicies {
    catalog: Arc<dyn MethodCatalog>,
    state: Mutex<State>,
    failing: AtomicBool,
}

impl FakePolicies {
    /// Empty policies over `catalog`.
    pub(crate) fn new(catalog: Arc<dyn MethodCatalog>) -> Self {
        Self {
            catalog,
            state: Mutex::default(),
            failing: AtomicBool::new(false),
        }
    }

    /// Make every later call fail with [`PermissionsError::Internal`].
    pub(crate) fn fail(&self) {
        self.failing.store(true, Ordering::SeqCst);
    }

    /// Set an entry as a person would in settings.
    pub(crate) fn set(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        target: Target,
        state: PermissionState,
    ) -> PolicyId {
        let mut guard = self.lock();
        let policy = guard.policy(user, agent);
        guard
            .policies
            .entry(policy)
            .or_default()
            .insert(target, (state, SetBy::Person));
        policy
    }

    /// Make `agent` for `user` use `policy`, as sharing does.
    pub(crate) fn share(&self, user: &MacroUserIdStr<'static>, agent: BotId, policy: PolicyId) {
        let mut guard = self.lock();
        guard
            .agents
            .insert((user.as_ref().to_owned(), agent), policy);
        guard.policies.entry(policy).or_default();
    }

    /// The session entry for `method`, if any.
    pub(crate) fn session_state(
        &self,
        session: AgentSessionId,
        method: &MethodKey,
    ) -> Option<PermissionState> {
        self.lock()
            .sessions
            .get(&(session, method.clone()))
            .copied()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn check(&self) -> Result<(), PermissionsError> {
        if self.failing.load(Ordering::SeqCst) {
            return Err(PermissionsError::Internal(rootcause::report!(
                "fake policies failing"
            )));
        }
        Ok(())
    }
}

#[async_trait]
impl AgentPolicies for FakePolicies {
    async fn resolve(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        session: AgentSessionId,
        methods: &[MethodKey],
    ) -> Result<Vec<Resolved>, PermissionsError> {
        self.check()?;
        let mut guard = self.lock();
        let policy = guard.policy(user, agent);
        Ok(methods
            .iter()
            .map(|method| {
                let target = Target::Method {
                    method: method.clone(),
                };
                let (state, level) = guard.effective(&*self.catalog, policy, session, &target);
                Resolved {
                    method: method.clone(),
                    state,
                    level,
                }
            })
            .collect())
    }

    async fn allow_for_session(
        &self,
        session: AgentSessionId,
        methods: &[MethodKey],
    ) -> Result<(), PermissionsError> {
        self.check()?;
        let mut guard = self.lock();
        for method in methods {
            guard
                .sessions
                .insert((session, method.clone()), PermissionState::Allow);
        }
        Ok(())
    }

    async fn view(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<PolicyView, PermissionsError> {
        self.check()?;
        let mut guard = self.lock();
        let policy = guard.policy(user, agent);
        Ok(guard.view(policy))
    }

    async fn effective(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        session: AgentSessionId,
        targets: &[Target],
    ) -> Result<Vec<Effective>, PermissionsError> {
        self.check()?;
        let mut guard = self.lock();
        let policy = guard.policy(user, agent);
        Ok(targets
            .iter()
            .map(|target| {
                let (state, level) = guard.effective(&*self.catalog, policy, session, target);
                Effective {
                    target: target.clone(),
                    state,
                    level,
                }
            })
            .collect())
    }

    async fn tighten(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        entries: &[(Target, PermissionState)],
    ) -> Result<PolicyView, PermissionsError> {
        self.check()?;
        let mut guard = self.lock();
        let policy = guard.policy(user, agent);
        for (target, state) in entries {
            let (current, _) = guard.policy_state(&*self.catalog, policy, target);
            if *state < current {
                return Err(PermissionsError::NotStricter {
                    target: target.clone(),
                    state: *state,
                });
            }
        }
        let map = guard.policies.entry(policy).or_default();
        for (target, state) in entries {
            map.insert(target.clone(), (*state, SetBy::Agent));
        }
        Ok(guard.view(policy))
    }
}

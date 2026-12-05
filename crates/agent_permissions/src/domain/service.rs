//! The service: resolution for the gate, "allow in this session", agents
//! tightening, and people editing and sharing policies.
//!
//! Every call is for one person (`user`), and the store only reads and writes
//! that person's rows. Macro's built-in agent has two ids (the classic chat
//! bot and the session bot); both resolve through the session bot's row.

#[cfg(test)]
mod test;

use std::future::Future;

use agent_fold::domain::log::AgentSessionId;
use bot_id::{BotId, MACRO_AI_BOT_ID, MACRO_NEW_BOT_ID};
use macro_user_id::user_id::MacroUserIdStr;
use strum::IntoEnumIterator;

use super::model::{
    AgentPolicyView, CatalogView, EntryChanges, EntrySet, Kind, MAX_METHODS, MethodKey,
    PermissionError, PermissionState, PolicyChoice, PolicyId, PolicyView, Resolution, ResolveScope,
    SetBy, Target,
};
use super::ports::{AgentDirectory, Catalog, PolicyStore, StoredAgentPolicy, WriteOutcome};
use super::resolve::{PolicyIndex, plan_writes, resolve_method, validate_changes};

/// What the gate and the HTTP API call.
pub trait AgentPermissions: Send + Sync + 'static {
    /// The SDK vocabulary policies are written in.
    fn catalog(&self) -> CatalogView;

    /// How each of `methods` resolves for `user`'s `scope.agent` in
    /// `scope.session`, in the order asked. Writes nothing.
    fn resolve(
        &self,
        user: &MacroUserIdStr<'static>,
        scope: ResolveScope,
        methods: &[String],
    ) -> impl Future<Output = Result<Vec<Resolution>, PermissionError>> + Send;

    /// Allow `methods` for the rest of `session`, from `user`'s "allow in this
    /// session" answer.
    fn allow_for_session(
        &self,
        user: &MacroUserIdStr<'static>,
        session: AgentSessionId,
        methods: &[String],
    ) -> impl Future<Output = Result<(), PermissionError>> + Send;

    /// `agent`, acting for `user`, tightens the policy it uses.
    fn tighten(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        entries: Vec<EntrySet>,
    ) -> impl Future<Output = Result<PolicyView, PermissionError>> + Send;

    /// `user`'s policy for `agent`, made (empty) if it has none.
    fn agent_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> impl Future<Output = Result<AgentPolicyView, PermissionError>> + Send;

    /// Change one of `user`'s policies: anything as a person, only tightening
    /// as an agent.
    fn edit_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        set_by: SetBy,
        policy: PolicyId,
        changes: EntryChanges,
    ) -> impl Future<Output = Result<PolicyView, PermissionError>> + Send;

    /// Point `agent` at another agent's policy or at one of its own. Only a
    /// person.
    fn choose_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        set_by: SetBy,
        agent: BotId,
        choice: PolicyChoice,
    ) -> impl Future<Output = Result<AgentPolicyView, PermissionError>> + Send;
}

/// The service over its ports.
pub struct AgentPermissionsService<Store, Cat, Agents> {
    store: Store,
    catalog: Cat,
    agents: Agents,
}

impl<Store, Cat, Agents> AgentPermissionsService<Store, Cat, Agents> {
    /// Build the service.
    pub fn new(store: Store, catalog: Cat, agents: Agents) -> Self {
        Self {
            store,
            catalog,
            agents,
        }
    }
}

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> PermissionError {
    PermissionError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// The id whose row an agent resolves through.
fn canonical_agent(agent: BotId) -> BotId {
    if agent == MACRO_AI_BOT_ID {
        MACRO_NEW_BOT_ID
    } else {
        agent
    }
}

/// Parse `methods` as catalog methods, refusing any the catalog lacks.
fn known_methods(
    catalog: &impl Catalog,
    methods: &[String],
) -> Result<Vec<MethodKey>, PermissionError> {
    check_method_count(methods)?;

    let mut keys = Vec::with_capacity(methods.len());
    let mut unknown = Vec::new();
    for method in methods {
        match MethodKey::parse(method) {
            Ok(key) if catalog.method(&key).is_some() => keys.push(key),
            Ok(key) => unknown.push(Target::Method { method: key }),
            Err(error) => return Err(PermissionError::Invalid(error.to_string())),
        }
    }

    if unknown.is_empty() {
        Ok(keys)
    } else {
        Err(PermissionError::UnknownTarget(unknown))
    }
}

fn check_method_count(methods: &[String]) -> Result<(), PermissionError> {
    if methods.len() > MAX_METHODS {
        return Err(PermissionError::Invalid(format!(
            "ask about at most {MAX_METHODS} methods"
        )));
    }
    Ok(())
}

/// The view of `agent`'s stored policy.
fn agent_view(agent: BotId, stored: StoredAgentPolicy) -> AgentPolicyView {
    // The agent on the policy longest is the one the others follow; ties
    // break by id so the answer is stable.
    let first = stored
        .agents
        .iter()
        .min_by_key(|on| (on.since, on.agent.as_uuid()))
        .map(|on| on.agent);
    let follows_agent_id = first.filter(|first| *first != agent);

    let shared_with = stored
        .agents
        .iter()
        .map(|on| on.agent)
        .filter(|other| *other != agent)
        .collect();

    AgentPolicyView {
        agent_id: agent,
        policy_id: stored.policy_id,
        entries: stored.entries,
        shared_with,
        follows_agent_id,
    }
}

impl<Store, Cat, Agents> AgentPermissionsService<Store, Cat, Agents>
where
    Store: PolicyStore,
    Cat: Catalog,
    Agents: AgentDirectory,
{
    async fn ensure_usable(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<(), PermissionError> {
        let usable = self.agents.usable(user, agent).await.map_err(internal)?;
        if usable {
            Ok(())
        } else {
            Err(PermissionError::NotFound)
        }
    }

    async fn write(
        &self,
        user: &MacroUserIdStr<'static>,
        set_by: SetBy,
        policy: PolicyId,
        changes: EntryChanges,
    ) -> Result<PolicyView, PermissionError> {
        validate_changes(&self.catalog, &changes)?;

        let catalog = &self.catalog;
        let outcome = self
            .store
            .write_entries(user, policy, set_by, move |entries| {
                plan_writes(catalog, entries, &changes, set_by)
            })
            .await
            .map_err(internal)?;

        match outcome {
            WriteOutcome::NotFound => Err(PermissionError::NotFound),
            WriteOutcome::Refused(error) => Err(error),
            WriteOutcome::Written(entries) => Ok(PolicyView {
                policy_id: policy,
                entries,
            }),
        }
    }

    async fn stored_view(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<AgentPolicyView, PermissionError> {
        let stored = self
            .store
            .agent_policy(user, agent)
            .await
            .map_err(internal)?
            .ok_or(PermissionError::NotFound)?;
        Ok(agent_view(agent, stored))
    }
}

impl<Store, Cat, Agents> AgentPermissions for AgentPermissionsService<Store, Cat, Agents>
where
    Store: PolicyStore,
    Cat: Catalog,
    Agents: AgentDirectory,
{
    fn catalog(&self) -> CatalogView {
        CatalogView {
            kinds: Kind::iter().collect(),
            entities: self.catalog.entities().to_vec(),
        }
    }

    async fn resolve(
        &self,
        user: &MacroUserIdStr<'static>,
        scope: ResolveScope,
        methods: &[String],
    ) -> Result<Vec<Resolution>, PermissionError> {
        check_method_count(methods)?;

        // Only well-formed methods can have entries; the rest resolve to
        // unknown below without a read.
        let keys: Vec<MethodKey> = methods
            .iter()
            .filter_map(|method| MethodKey::parse(method).ok())
            .collect();
        let inputs = self
            .store
            .resolution_inputs(user, canonical_agent(scope.agent), scope.session, &keys)
            .await
            .map_err(internal)?;

        let policy = PolicyIndex::new(&inputs.policy);
        Ok(methods
            .iter()
            .map(|method| resolve_method(&self.catalog, &policy, &inputs.session, method))
            .collect())
    }

    async fn allow_for_session(
        &self,
        user: &MacroUserIdStr<'static>,
        session: AgentSessionId,
        methods: &[String],
    ) -> Result<(), PermissionError> {
        let keys = known_methods(&self.catalog, methods)?;
        if keys.is_empty() {
            return Ok(());
        }

        self.store
            .set_session_entries(user, session, &keys, PermissionState::Allow, SetBy::Person)
            .await
            .map_err(internal)
    }

    async fn tighten(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        entries: Vec<EntrySet>,
    ) -> Result<PolicyView, PermissionError> {
        let policy = self
            .store
            .ensure_agent_policy(user, canonical_agent(agent))
            .await
            .map_err(internal)?;
        let changes = EntryChanges {
            set: entries,
            clear: Vec::new(),
        };
        self.write(user, SetBy::Agent, policy, changes).await
    }

    async fn agent_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<AgentPolicyView, PermissionError> {
        let agent = canonical_agent(agent);
        self.ensure_usable(user, agent).await?;

        self.store
            .ensure_agent_policy(user, agent)
            .await
            .map_err(internal)?;
        self.stored_view(user, agent).await
    }

    async fn edit_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        set_by: SetBy,
        policy: PolicyId,
        changes: EntryChanges,
    ) -> Result<PolicyView, PermissionError> {
        self.write(user, set_by, policy, changes).await
    }

    async fn choose_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        set_by: SetBy,
        agent: BotId,
        choice: PolicyChoice,
    ) -> Result<AgentPolicyView, PermissionError> {
        // Following can loosen (the other agent's policy may allow more), so
        // only a person chooses.
        if set_by != SetBy::Person {
            return Err(PermissionError::NeedsPerson);
        }

        let agent = canonical_agent(agent);
        self.ensure_usable(user, agent).await?;

        match choice {
            PolicyChoice::Follow(other) => {
                let other = canonical_agent(other);
                if other == agent {
                    return Err(PermissionError::Invalid(
                        "an agent can't follow itself".to_owned(),
                    ));
                }
                self.ensure_usable(user, other).await?;

                let policy = self
                    .store
                    .ensure_agent_policy(user, other)
                    .await
                    .map_err(internal)?;
                self.store
                    .point_agent(user, agent, policy)
                    .await
                    .map_err(internal)?;
            }
            PolicyChoice::Own => {
                self.store
                    .detach_agent(user, agent)
                    .await
                    .map_err(internal)?;
            }
        }

        self.stored_view(user, agent).await
    }
}

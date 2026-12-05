//! [`AgentPolicies`] over the policy store (`agent_permissions`), in
//! process: the gate resolves and allows for the session owner, and the
//! permission tools show and tighten the agent's policy.

use agent_code_mode::domain::permissions::{
    AgentPolicies, Effective, Kind, Level, MethodKey, PermissionState, PermissionsError,
    PolicyEntry, PolicyId, PolicyView, Resolved, SetBy, Target,
};
use agent_permissions::domain::model as store;
use agent_permissions::domain::service::AgentPermissions;
use agent_session::domain::model::AgentSessionId;
use agent_session::domain::ports::AgentSessionRepo;
use async_trait::async_trait;
use bot_id::BotId;
use macro_user_id::user_id::MacroUserIdStr;

#[cfg(test)]
mod test;

/// The policy store as the gate's port. `sessions` names the person whose
/// session entries an "Allow in this session" writes: the session's owner.
pub struct StorePolicies<Permissions, Sessions> {
    /// The policy service.
    pub permissions: Permissions,
    /// The sessions, for their owners.
    pub sessions: Sessions,
}

/// An agent directory that lets every agent through: the gate only asks
/// about a session's owner and that session's own agent, both already
/// authorized by the session.
pub struct SessionAgents;

impl agent_permissions::domain::ports::AgentDirectory for SessionAgents {
    type Err = std::convert::Infallible;

    async fn usable(&self, _: &MacroUserIdStr<'static>, _: BotId) -> Result<bool, Self::Err> {
        Ok(true)
    }
}

fn internal(error: impl std::fmt::Debug) -> PermissionsError {
    PermissionsError::Internal(rootcause::report!("{error:?}").into_dynamic())
}

fn to_kind(kind: store::Kind) -> Kind {
    match kind {
        store::Kind::Read => Kind::Read,
        store::Kind::Write => Kind::Write,
        store::Kind::Send => Kind::Send,
        store::Kind::Delete => Kind::Delete,
    }
}

fn from_kind(kind: Kind) -> store::Kind {
    match kind {
        Kind::Read => store::Kind::Read,
        Kind::Write => store::Kind::Write,
        Kind::Send => store::Kind::Send,
        Kind::Delete => store::Kind::Delete,
    }
}

fn to_state(state: store::PermissionState) -> PermissionState {
    match state {
        store::PermissionState::Allow => PermissionState::Allow,
        store::PermissionState::Ask => PermissionState::Ask,
        store::PermissionState::Deny => PermissionState::Deny,
    }
}

fn from_state(state: PermissionState) -> store::PermissionState {
    match state {
        PermissionState::Allow => store::PermissionState::Allow,
        PermissionState::Ask => store::PermissionState::Ask,
        PermissionState::Deny => store::PermissionState::Deny,
    }
}

fn to_level(matched: store::MatchedLevel) -> Level {
    match matched {
        store::MatchedLevel::Session => Level::Session,
        store::MatchedLevel::Method => Level::Method,
        store::MatchedLevel::EntityKind => Level::EntityKind,
        store::MatchedLevel::Kind => Level::Kind,
        store::MatchedLevel::Default => Level::Default,
        store::MatchedLevel::UnknownMethod => Level::Unknown,
    }
}

fn to_target(target: &store::Target) -> Target {
    match target {
        store::Target::Kind { kind } => Target::Kind {
            kind: to_kind(*kind),
        },
        store::Target::EntityKind { entity, kind } => Target::EntityKind {
            entity: entity.as_str().to_owned(),
            kind: to_kind(*kind),
        },
        store::Target::Method { method } => Target::Method {
            method: MethodKey(method.as_str().to_owned()),
        },
    }
}

fn from_target(target: &Target) -> Result<store::Target, PermissionsError> {
    Ok(match target {
        Target::Kind { kind } => store::Target::Kind {
            kind: from_kind(*kind),
        },
        Target::EntityKind { entity, kind } => store::Target::EntityKind {
            entity: store::EntityName::parse(entity).map_err(internal)?,
            kind: from_kind(*kind),
        },
        Target::Method { method } => store::Target::Method {
            method: store::MethodKey::parse(method.as_str()).map_err(internal)?,
        },
    })
}

fn to_view(policy: store::PolicyId, entries: &[store::PolicyEntry]) -> PolicyView {
    PolicyView {
        policy_id: PolicyId(policy.0),
        entries: entries
            .iter()
            .map(|entry| PolicyEntry {
                target: to_target(&entry.target),
                state: to_state(entry.state),
                set_by: match entry.set_by {
                    store::SetBy::Person => SetBy::Person,
                    store::SetBy::Agent => SetBy::Agent,
                },
            })
            .collect(),
    }
}

fn method_strings(methods: &[MethodKey]) -> Vec<String> {
    methods
        .iter()
        .map(|method| method.as_str().to_owned())
        .collect()
}

#[async_trait]
impl<Permissions, Sessions> AgentPolicies for StorePolicies<Permissions, Sessions>
where
    Permissions: AgentPermissions,
    Sessions: AgentSessionRepo + Send + Sync + 'static,
{
    async fn resolve(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        session: AgentSessionId,
        methods: &[MethodKey],
    ) -> Result<Vec<Resolved>, PermissionsError> {
        let resolutions = self
            .permissions
            .resolve(
                user,
                store::ResolveScope {
                    agent,
                    session: Some(session),
                },
                &method_strings(methods),
            )
            .await
            .map_err(internal)?;
        Ok(resolutions
            .into_iter()
            .map(|resolution| Resolved {
                method: MethodKey(resolution.method),
                state: to_state(resolution.state),
                level: to_level(resolution.matched),
            })
            .collect())
    }

    async fn allow_for_session(
        &self,
        session: AgentSessionId,
        methods: &[MethodKey],
    ) -> Result<(), PermissionsError> {
        let row = self.sessions.get(session).await.map_err(internal)?;
        let owner = row.owner_user().map_err(internal)?;
        self.permissions
            .allow_for_session(owner, session, &method_strings(methods))
            .await
            .map_err(internal)
    }

    async fn view(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<PolicyView, PermissionsError> {
        let policy = self
            .permissions
            .agent_policy(user, agent)
            .await
            .map_err(internal)?;
        Ok(to_view(policy.policy_id, &policy.entries))
    }

    async fn effective(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        session: AgentSessionId,
        targets: &[Target],
    ) -> Result<Vec<Effective>, PermissionsError> {
        let policy = self
            .permissions
            .agent_policy(user, agent)
            .await
            .map_err(internal)?;
        let entry = |target: &store::Target| {
            policy
                .entries
                .iter()
                .find(|entry| &entry.target == target)
                .map(|entry| to_state(entry.state))
        };
        let kind_state = |kind: store::Kind| match entry(&store::Target::Kind { kind }) {
            Some(state) => (state, Level::Kind),
            None => (to_state(store::FALLBACK_STATE), Level::Default),
        };
        let mut effective = Vec::with_capacity(targets.len());
        for target in targets {
            let (state, level) = match from_target(target)? {
                store::Target::Kind { kind } => kind_state(kind),
                stored @ store::Target::EntityKind { kind, .. } => match entry(&stored) {
                    Some(state) => (state, Level::EntityKind),
                    None => kind_state(kind),
                },
                store::Target::Method { method } => {
                    let resolved = self
                        .resolve(
                            user,
                            agent,
                            session,
                            &[MethodKey(method.as_str().to_owned())],
                        )
                        .await?;
                    resolved
                        .into_iter()
                        .next()
                        .map_or((PermissionState::Deny, Level::Unknown), |resolved| {
                            (resolved.state, resolved.level)
                        })
                }
            };
            effective.push(Effective {
                target: target.clone(),
                state,
                level,
            });
        }
        Ok(effective)
    }

    async fn tighten(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        entries: &[(Target, PermissionState)],
    ) -> Result<PolicyView, PermissionsError> {
        let sets = entries
            .iter()
            .map(|(target, state)| {
                Ok(store::EntrySet {
                    target: from_target(target)?,
                    state: from_state(*state),
                })
            })
            .collect::<Result<Vec<_>, PermissionsError>>()?;
        match self.permissions.tighten(user, agent, sets).await {
            Ok(view) => Ok(to_view(view.policy_id, &view.entries)),
            Err(store::PermissionError::WouldLoosen(targets)) => {
                let target = targets.first().map(to_target);
                let state = target.as_ref().and_then(|target| {
                    entries
                        .iter()
                        .find(|(asked, _)| asked == target)
                        .map(|(_, state)| *state)
                });
                match (target, state) {
                    (Some(target), Some(state)) => {
                        Err(PermissionsError::NotStricter { target, state })
                    }
                    _ => Err(internal("an agent can only tighten permissions")),
                }
            }
            Err(error) => Err(internal(error)),
        }
    }
}

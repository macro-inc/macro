//! What an agent may do, as the agent sees and changes it: show the
//! current permissions, tighten them at once, and propose anything looser
//! for the person to apply.

use super::permissions::{
    AgentPolicies, Effective, Kind, Level, MethodCatalog, MethodInfo, PermissionState,
    PermissionsError, PolicyId, Target,
};
use agent_session::domain::model::AgentSessionId;
use bot_id::BotId;
use macro_user_id::user_id::MacroUserIdStr;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// Most targets one call may name.
pub const MAX_TARGETS: usize = 50;
/// Longest `reason`, in characters.
pub const MAX_REASON_CHARS: usize = 500;
/// Every kind, in the order rows show them.
const KINDS: [Kind; 4] = [Kind::Read, Kind::Write, Kind::Send, Kind::Delete];
/// What every reply ends with: how changes are made, and not to work around
/// a refusal.
const CHANGE_HOW: &str = "Tightening with ChangePermissions applies at once; anything looser is only a proposal until the person applies it in the chat card. Never try blocked or declined work another way.";

/// Whose permissions: the agent, acting for the session owner, in one session.
#[derive(Debug, Clone)]
pub struct PermissionSubject {
    /// The session owner, whose policy applies.
    pub user: MacroUserIdStr<'static>,
    /// The session's agent.
    pub agent: BotId,
    /// The session.
    pub session: AgentSessionId,
}

/// One requested setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PermissionChange {
    /// What to change: `{ "kind" }`, `{ "entity", "kind" }` or `{ "method" }`.
    pub target: Target,
    /// The state to set: `allow`, `ask` or `deny`.
    pub state: PermissionState,
}

/// One target's current permission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRow {
    /// What the row covers.
    pub target: Target,
    /// Its effective state.
    pub state: PermissionState,
    /// Where the state came from.
    pub level: Level,
    /// The methods it covers, for entity × kind and method targets; a kind
    /// covers too many to list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub methods: Option<Vec<MethodInfo>>,
}

/// `ShowPermissions`' result: the agent's current permissions as a card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PermissionsShown {
    /// The agent.
    #[schemars(with = "String")]
    pub agent_id: BotId,
    /// The policy it uses.
    pub policy_id: PolicyId,
    /// The session the states are for.
    #[schemars(with = "String")]
    pub session_id: AgentSessionId,
    /// Why the agent showed them, as it told the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// One row per target.
    pub rows: Vec<PermissionRow>,
    /// What the agent reads.
    pub message: String,
}

/// A setting applied at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AppliedChange {
    /// What changed.
    pub target: Target,
    /// The effective state before.
    pub from: PermissionState,
    /// The state set.
    pub to: PermissionState,
}

/// A looser setting, waiting for the person to apply it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposedChange {
    /// What would change.
    pub target: Target,
    /// The effective state now.
    pub current: PermissionState,
    /// The state proposed.
    pub proposed: PermissionState,
    /// How many methods the target covers.
    pub method_count: u32,
}

/// `ChangePermissions`' result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PermissionsChanged {
    /// The agent.
    #[schemars(with = "String")]
    pub agent_id: BotId,
    /// The policy changed or proposed for.
    pub policy_id: PolicyId,
    /// The session the current states are for.
    #[schemars(with = "String")]
    pub session_id: AgentSessionId,
    /// Why, as the agent told the person.
    pub reason: String,
    /// Stricter settings, already in effect.
    pub applied: Vec<AppliedChange>,
    /// Looser settings, in effect only once the person applies them.
    pub proposed: Vec<ProposedChange>,
    /// What the agent reads.
    pub message: String,
}

/// Why a permission tool call failed.
#[derive(Debug, thiserror::Error)]
pub enum PermissionSettingsError {
    /// The call names something wrong; the text says how to fix it.
    #[error("{0}")]
    Invalid(String),
    /// The policy store failed; nothing was changed.
    #[error(
        "permissions could not be read or changed right now; nothing was changed. Try again later."
    )]
    Unavailable(#[source] PermissionsError),
}

impl From<PermissionsError> for PermissionSettingsError {
    fn from(error: PermissionsError) -> Self {
        match error {
            // The state moved between the read and the write; the agent can
            // show permissions again and retry.
            PermissionsError::NotStricter { .. } => Self::Invalid(format!(
                "{error}. Permissions changed meanwhile; nothing was changed. Call ShowPermissions and try again."
            )),
            PermissionsError::Internal(_) => Self::Unavailable(error),
        }
    }
}

/// Showing and changing an agent's permissions.
#[derive(Clone)]
pub struct PermissionSettings {
    policies: Arc<dyn AgentPolicies>,
    catalog: Arc<dyn MethodCatalog>,
}

impl PermissionSettings {
    /// Over the policy store and the SDK catalog.
    pub fn new(policies: Arc<dyn AgentPolicies>, catalog: Arc<dyn MethodCatalog>) -> Self {
        Self { policies, catalog }
    }

    /// The agent's current permissions: `targets`, or with none named the
    /// four kinds and every target someone set on the policy.
    #[tracing::instrument(
        name = "agent_permissions.show",
        skip_all,
        fields(
            session_id = %subject.session,
            agent_id = %subject.agent,
            targets = targets.len(),
            rows = tracing::field::Empty,
        )
    )]
    pub async fn show(
        &self,
        subject: &PermissionSubject,
        targets: Vec<Target>,
        reason: Option<String>,
    ) -> Result<PermissionsShown, PermissionSettingsError> {
        let reason = reason.map(check_reason).transpose()?;
        if targets.len() > MAX_TARGETS {
            return Err(PermissionSettingsError::Invalid(format!(
                "Name at most {MAX_TARGETS} targets, or none to show them all."
            )));
        }
        for target in &targets {
            self.validate(target)?;
        }
        let view = self.policies.view(&subject.user, subject.agent).await?;
        let targets = if targets.is_empty() {
            let mut all: Vec<Target> = KINDS.map(|kind| Target::Kind { kind }).to_vec();
            all.extend(view.entries.iter().map(|entry| entry.target.clone()));
            all
        } else {
            targets
        };
        let targets = dedup(targets);
        let effective = self.effective(subject, &targets).await?;
        let rows: Vec<PermissionRow> = effective
            .into_iter()
            .map(
                |Effective {
                     target,
                     state,
                     level,
                 }| PermissionRow {
                    methods: match target {
                        Target::Kind { .. } => None,
                        _ => Some(self.catalog.methods(&target)),
                    },
                    target,
                    state,
                    level,
                },
            )
            .collect();
        tracing::Span::current().record("rows", rows.len());
        let message = format!(
            "The person sees {} permission {} in the chat card. {CHANGE_HOW}",
            rows.len(),
            plural(rows.len(), "row", "rows"),
        );
        Ok(PermissionsShown {
            agent_id: subject.agent,
            policy_id: view.policy_id,
            session_id: subject.session,
            reason,
            rows,
            message,
        })
    }

    /// Apply every setting stricter than its current effective state at
    /// once, as the agent; propose every looser one for the person to apply.
    /// Settings equal to the current state change nothing.
    #[tracing::instrument(
        name = "agent_permissions.change",
        skip_all,
        fields(
            session_id = %subject.session,
            agent_id = %subject.agent,
            entries = set.len(),
            applied = tracing::field::Empty,
            proposed = tracing::field::Empty,
            unchanged = tracing::field::Empty,
        )
    )]
    pub async fn change(
        &self,
        subject: &PermissionSubject,
        set: Vec<PermissionChange>,
        reason: String,
    ) -> Result<PermissionsChanged, PermissionSettingsError> {
        let reason = check_reason(reason)?;
        if set.is_empty() || set.len() > MAX_TARGETS {
            return Err(PermissionSettingsError::Invalid(format!(
                "set must name 1 to {MAX_TARGETS} targets; nothing was changed."
            )));
        }
        let mut seen = BTreeSet::new();
        for change in &set {
            self.validate(&change.target)?;
            if !seen.insert(&change.target) {
                return Err(PermissionSettingsError::Invalid(format!(
                    "{} is in set twice; name each target once. Nothing was changed.",
                    change.target
                )));
            }
        }
        let targets: Vec<Target> = set.iter().map(|change| change.target.clone()).collect();
        let effective = self.effective(subject, &targets).await?;

        let mut applied = Vec::new();
        let mut proposed = Vec::new();
        let mut unchanged = Vec::new();
        for (change, current) in set.into_iter().zip(effective) {
            match change.state.cmp(&current.state) {
                std::cmp::Ordering::Greater => applied.push(AppliedChange {
                    target: change.target,
                    from: current.state,
                    to: change.state,
                }),
                std::cmp::Ordering::Less => proposed.push(ProposedChange {
                    method_count: u32::try_from(self.catalog.methods(&change.target).len())
                        .unwrap_or(u32::MAX),
                    target: change.target,
                    current: current.state,
                    proposed: change.state,
                }),
                std::cmp::Ordering::Equal => unchanged.push(change),
            }
        }
        let span = tracing::Span::current();
        span.record("applied", applied.len());
        span.record("proposed", proposed.len());
        span.record("unchanged", unchanged.len());

        let policy_id = if applied.is_empty() {
            self.policies
                .view(&subject.user, subject.agent)
                .await?
                .policy_id
        } else {
            let entries: Vec<(Target, PermissionState)> = applied
                .iter()
                .map(|change| (change.target.clone(), change.to))
                .collect();
            self.policies
                .tighten(&subject.user, subject.agent, &entries)
                .await?
                .policy_id
        };
        let message = change_message(&applied, &proposed, &unchanged);
        Ok(PermissionsChanged {
            agent_id: subject.agent,
            policy_id,
            session_id: subject.session,
            reason,
            applied,
            proposed,
            message,
        })
    }

    async fn effective(
        &self,
        subject: &PermissionSubject,
        targets: &[Target],
    ) -> Result<Vec<Effective>, PermissionSettingsError> {
        let effective = self
            .policies
            .effective(&subject.user, subject.agent, subject.session, targets)
            .await?;
        // One state per target, in order, or the split below would pair a
        // setting with another target's state.
        if effective.len() != targets.len()
            || effective
                .iter()
                .zip(targets)
                .any(|(effective, target)| &effective.target != target)
        {
            return Err(PermissionSettingsError::Unavailable(
                PermissionsError::Internal(rootcause::report!(
                    "effective states did not match the targets asked"
                )),
            ));
        }
        Ok(effective)
    }

    /// A target the SDK has, or a fix-it error.
    fn validate(&self, target: &Target) -> Result<(), PermissionSettingsError> {
        match target {
            Target::Kind { .. } => Ok(()),
            Target::EntityKind { entity, kind } => {
                if self.catalog.entity_label(entity).is_none() {
                    return Err(PermissionSettingsError::Invalid(format!(
                        "The SDK has no entity `{entity}`. Use an SDK entity name as DescribeCodeTools lists it (e.g. `tasks`, `email`); nothing was changed."
                    )));
                }
                if self.catalog.methods(target).is_empty() {
                    return Err(PermissionSettingsError::Invalid(format!(
                        "`{entity}` has no {} methods; target a kind it has, a whole kind, or one method. Nothing was changed.",
                        kind.as_str()
                    )));
                }
                Ok(())
            }
            Target::Method { method } => {
                if self.catalog.describe(method).is_none() {
                    return Err(PermissionSettingsError::Invalid(format!(
                        "The SDK has no method `{method}`. Use a method key as it is called, e.g. `tasks.create` or `Task.rename`; nothing was changed."
                    )));
                }
                Ok(())
            }
        }
    }
}

fn check_reason(reason: String) -> Result<String, PermissionSettingsError> {
    let reason = reason.trim().to_owned();
    if reason.is_empty() {
        return Err(PermissionSettingsError::Invalid(
            "reason is empty; say in one plain sentence why, for the person. Nothing was changed."
                .into(),
        ));
    }
    if reason.chars().count() > MAX_REASON_CHARS {
        return Err(PermissionSettingsError::Invalid(format!(
            "reason is longer than {MAX_REASON_CHARS} characters; keep it to one plain sentence. Nothing was changed."
        )));
    }
    Ok(reason)
}

/// `targets` without repeats, first occurrence kept.
fn dedup(targets: Vec<Target>) -> Vec<Target> {
    let mut seen = BTreeSet::new();
    targets
        .into_iter()
        .filter(|target| seen.insert(target.clone()))
        .collect()
}

fn plural(count: usize, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 { one } else { many }
}

fn change_message(
    applied: &[AppliedChange],
    proposed: &[ProposedChange],
    unchanged: &[PermissionChange],
) -> String {
    let mut parts = Vec::new();
    if !applied.is_empty() {
        let list: Vec<String> = applied
            .iter()
            .map(|change| format!("{} is now {}", change.target, change.to.as_str()))
            .collect();
        parts.push(format!("Applied now: {}.", list.join("; ")));
    }
    if !proposed.is_empty() {
        let list: Vec<String> = proposed
            .iter()
            .map(|change| {
                format!(
                    "{} from {} to {}",
                    change.target,
                    change.current.as_str(),
                    change.proposed.as_str()
                )
            })
            .collect();
        parts.push(format!(
            "Proposed to the person: {}. Not in effect: the person must apply it in the chat card, so stop here and let them decide; don't retry the work until they have.",
            list.join("; ")
        ));
    }
    if !unchanged.is_empty() {
        let list: Vec<String> = unchanged
            .iter()
            .map(|change| format!("{} is already {}", change.target, change.state.as_str()))
            .collect();
        parts.push(format!("Unchanged: {}.", list.join("; ")));
    }
    parts.push(CHANGE_HOW.to_owned());
    parts.join(" ")
}

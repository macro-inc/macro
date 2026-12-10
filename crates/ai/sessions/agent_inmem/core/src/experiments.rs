//! Experimental agent capabilities resolved at the turn boundary.
//!
//! Every experimental agent pattern lives as one `bool` field on
//! [`AgentExperiments`] (defaulting to `false`, strictly fail-closed) and is
//! resolved in one [`FeatureFlags::load`] snapshot per conversation turn through
//! [`ExperimentResolver`]. Keeping resolution at the turn boundary preserves
//! zero-network session attach, warm-up, and lossless idle release while keeping
//! live kill-switch and transient-error recovery semantics intact. Define each
//! experiment in [`AgentExperiments`] and [`ExperimentOverrides`]. Experiments
//! with remote flags also have [`ExperimentDefaults`].

use std::{future::Future, pin::Pin};

use agent_session_core::model::AgentSessionId;
use feature_flags_core::{FeatureFlags, FlagSnapshot};
use macro_user_id::user_id::MacroUserIdStr;

#[cfg(test)]
mod test;

/// PostHog key controlling top-level subagent delegation.
pub const SUBAGENT_ORCHESTRATOR_FLAG: &str = "subagent-orchestrator";

/// PostHog key controlling automatic skill routing and SDK entity routing.
pub const AUTO_SKILLS_FLAG: &str = "auto-skills";

/// Experimental capabilities active for one in-memory agent session.
///
/// Every field defaults to `false` via [`Default`] (strictly fail-closed).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AgentExperiments {
    /// Top-level session delegates workspace tool work through subagents.
    /// Structurally forced `false` for child subagent sessions via
    /// [`Self::for_child_subagent`] so children can never recurse.
    pub subagent_orchestrator: bool,
    /// Conversation turns route and load relevant user skills automatically.
    pub auto_skills: bool,
    /// Code-mode turns route SDK entity areas instead of carrying all guidance.
    pub entity_routing: bool,
    /// The local harness batches wakes for sibling child completions.
    pub subagent_sibling_wakes: bool,
    /// Use guide-first SDK routing for a trusted initial Delegate action. Local only.
    pub first_delegate_sdk_guidance: bool,
}

impl AgentExperiments {
    /// Evaluate every experiment flag from one loaded [`FlagSnapshot`].
    ///
    /// Precedence per flag:
    /// 1. Explicit entry in `overrides` (`Some(value)`).
    /// 2. Key present in `snapshot` (`snapshot.is_enabled(key)`).
    /// 3. Fallback in `defaults`.
    #[must_use]
    pub fn from_snapshot(
        snapshot: &FlagSnapshot,
        defaults: ExperimentDefaults,
        overrides: ExperimentOverrides,
    ) -> Self {
        Self {
            subagent_orchestrator: eval_flag(
                snapshot,
                SUBAGENT_ORCHESTRATOR_FLAG,
                defaults.subagent_orchestrator,
                overrides.subagent_orchestrator,
            ),
            auto_skills: eval_flag(
                snapshot,
                AUTO_SKILLS_FLAG,
                defaults.auto_skills,
                overrides.auto_skills,
            ),
            entity_routing: eval_flag(
                snapshot,
                AUTO_SKILLS_FLAG,
                defaults.entity_routing,
                overrides.entity_routing,
            ),
            // Both sides of the outbox use one deployment-wide local override.
            subagent_sibling_wakes: matches!(overrides.subagent_sibling_wakes, Some(true)),
            first_delegate_sdk_guidance: overrides.first_delegate_sdk_guidance.unwrap_or(false),
        }
    }

    /// Disable `subagent_orchestrator` while keeping other session experiments
    /// intact. Used for child subagent sessions (anti-recursion), unseen
    /// background sessions (`ReplyDelivery::Unseen`), and scoped sessions.
    #[must_use]
    pub const fn without_delegation(mut self) -> Self {
        self.subagent_orchestrator = false;
        self
    }

    /// Child subagent sessions can never delegate further.
    #[must_use]
    pub const fn for_child_subagent(self) -> Self {
        self.without_delegation()
    }
}

fn eval_flag(
    snapshot: &FlagSnapshot,
    key: &str,
    default: bool,
    override_value: Option<bool>,
) -> bool {
    if let Some(value) = override_value {
        return value;
    }
    if snapshot.get(key).is_some() {
        snapshot.is_enabled(key)
    } else {
        default
    }
}

/// Fallback values used when a flag key is absent or the flag provider fails.
///
/// Production and development deployments always construct
/// [`ExperimentDefaults::prod()`] (all `false`, strictly fail-closed) at the
/// service composition root.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExperimentDefaults {
    /// Default for [`AgentExperiments::subagent_orchestrator`].
    pub subagent_orchestrator: bool,
    /// Default for [`AgentExperiments::auto_skills`].
    pub auto_skills: bool,
    /// Default for [`AgentExperiments::entity_routing`].
    pub entity_routing: bool,
}

impl ExperimentDefaults {
    /// Strictly fail-closed defaults for production and development.
    #[must_use]
    pub const fn prod() -> Self {
        Self {
            subagent_orchestrator: false,
            auto_skills: false,
            entity_routing: false,
        }
    }

    /// Fail-closed defaults for local development (opt in via overrides or flags).
    #[must_use]
    pub const fn local() -> Self {
        Self::prod()
    }

    /// Apply explicit overrides onto these defaults without a remote snapshot.
    #[must_use]
    pub const fn apply(self, overrides: ExperimentOverrides) -> AgentExperiments {
        AgentExperiments {
            subagent_orchestrator: match overrides.subagent_orchestrator {
                Some(value) => value,
                None => self.subagent_orchestrator,
            },
            auto_skills: match overrides.auto_skills {
                Some(value) => value,
                None => self.auto_skills,
            },
            entity_routing: match overrides.entity_routing {
                Some(value) => value,
                None => self.entity_routing,
            },
            subagent_sibling_wakes: matches!(overrides.subagent_sibling_wakes, Some(true)),
            first_delegate_sdk_guidance: matches!(
                overrides.first_delegate_sdk_guidance,
                Some(true)
            ),
        }
    }
}

/// Explicit per-experiment overrides for tests and local-only configuration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExperimentOverrides {
    /// Override for [`AgentExperiments::subagent_orchestrator`].
    pub subagent_orchestrator: Option<bool>,
    /// Override for [`AgentExperiments::auto_skills`].
    pub auto_skills: Option<bool>,
    /// Override for [`AgentExperiments::entity_routing`].
    pub entity_routing: Option<bool>,
    /// Local composition override for batching sibling completion wakes.
    pub subagent_sibling_wakes: Option<bool>,
    /// Local override for [`AgentExperiments::first_delegate_sdk_guidance`].
    pub first_delegate_sdk_guidance: Option<bool>,
}

/// Single composition-root boundary that resolves all [`AgentExperiments`] for
/// an authenticated session owner in one snapshot load.
pub trait ExperimentResolver: Send + Sync {
    /// Resolve all experimental agent flags for `owner`.
    fn resolve<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = AgentExperiments> + Send + 'a>>;
}

/// Fixed [`AgentExperiments`] returned for every owner without network calls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StaticExperiments(pub AgentExperiments);

impl ExperimentResolver for StaticExperiments {
    fn resolve<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = AgentExperiments> + Send + 'a>> {
        let experiments = self.0;
        Box::pin(async move { experiments })
    }
}

/// Checks whether a session carries a restricting scope (such as `Generation`,
/// `NoSend`, `DryRun`, `ArtifactView`, or `ArtifactUse`).
///
/// Called only when [`AgentExperiments::subagent_orchestrator`] is enabled so
/// Flag-OFF turns execute zero scope queries. Implementations must fail closed
/// (returning `true` on lookup error) so delegation stays disabled whenever
/// scope cannot be confirmed.
pub trait SessionScopeGuard: Send + Sync + 'static {
    /// Whether `session` is restricted by any session scope.
    fn is_scoped(&self, session: AgentSessionId)
    -> Pin<Box<dyn Future<Output = bool> + Send + '_>>;
}

/// Evaluates all [`AgentExperiments`] from a single [`FeatureFlags::load`]
/// snapshot per turn, failing closed to `defaults` on missing keys or
/// provider errors.
pub struct FlaggedExperimentResolver<F> {
    flags: F,
    defaults: ExperimentDefaults,
    overrides: ExperimentOverrides,
}

impl<F: FeatureFlags> FlaggedExperimentResolver<F> {
    /// Compose with a feature-flag provider whose load has a bounded deadline.
    pub fn new(flags: F, defaults: ExperimentDefaults) -> Self {
        Self {
            flags,
            defaults,
            overrides: ExperimentOverrides::default(),
        }
    }

    /// Apply explicit overrides ahead of remote flag evaluation.
    #[must_use]
    pub fn with_overrides(mut self, overrides: ExperimentOverrides) -> Self {
        self.overrides = overrides;
        self
    }
}

impl<F: FeatureFlags> ExperimentResolver for FlaggedExperimentResolver<F> {
    fn resolve<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = AgentExperiments> + Send + 'a>> {
        Box::pin(async move {
            match self.flags.load(owner).await {
                Ok(snapshot) => {
                    AgentExperiments::from_snapshot(&snapshot, self.defaults, self.overrides)
                }
                Err(error) => {
                    tracing::warn!(
                        ?error,
                        "feature flags unavailable; falling back to experiment defaults"
                    );
                    self.defaults.apply(self.overrides)
                }
            }
        })
    }
}

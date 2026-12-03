//! Shared task-status rollout evaluation over the feature-flag port.

use std::{future::Future, pin::Pin, sync::Arc};

use feature_flags::{ServiceContext, ServiceFeatureFlags};
use macro_env::Environment;

use crate::TaskStatusRollout;

/// The same key used by the web registry for new Backlog selections.
pub const BACKLOG_FLAG_KEY: &str = "enable-task-backlog";
/// One stable identity across user routes, imports, and background writers.
pub const TASK_STATUS_ROLLOUT_CONTEXT: ServiceContext = ServiceContext::new("task-statuses");

/// Evaluates a global rollout without inventing or borrowing a user identity.
pub struct FeatureFlagTaskStatusRollout<F> {
    flags: Option<Arc<F>>,
    development_default: bool,
}

impl<F> std::fmt::Debug for FeatureFlagTaskStatusRollout<F> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FeatureFlagTaskStatusRollout")
            .field("development_default", &self.development_default)
            .finish_non_exhaustive()
    }
}

impl<F> FeatureFlagTaskStatusRollout<F> {
    /// Missing local/development configuration defaults on; production defaults off.
    pub fn new(flags: Option<Arc<F>>, environment: Environment) -> Self {
        Self {
            flags,
            development_default: matches!(environment, Environment::Local | Environment::Develop),
        }
    }
}

impl<F: ServiceFeatureFlags + 'static> FeatureFlagTaskStatusRollout<F> {
    #[tracing::instrument(name = "task_status.backlog_gate", skip_all, fields(enabled))]
    async fn read_enabled(&self) -> bool {
        let enabled = match &self.flags {
            None => self.development_default,
            Some(flags) => match flags.load_service(TASK_STATUS_ROLLOUT_CONTEXT).await {
                Ok(snapshot) => snapshot
                    .get(BACKLOG_FLAG_KEY)
                    .map(|_| snapshot.is_enabled(BACKLOG_FLAG_KEY))
                    .unwrap_or(self.development_default),
                Err(error) => {
                    tracing::warn!(?error, "task-status rollout evaluation failed closed");
                    false
                }
            },
        };
        tracing::Span::current().record("enabled", enabled);
        enabled
    }
}

impl<F: ServiceFeatureFlags + 'static> TaskStatusRollout for FeatureFlagTaskStatusRollout<F> {
    fn backlog_enabled(&self) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        Box::pin(self.read_enabled())
    }
}

//! Settings for the task owner's completion policy.

use entity_access::domain::models::TeamRole;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The account or team that controls one completion policy.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TaskSettingsScope {
    Personal,
    Team,
}

/// A policy and the caller's edit capability.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct TaskCompletionSettings {
    pub prevent_completing_blocked_tasks: bool,
    pub scope: TaskSettingsScope,
    pub team_id: Option<Uuid>,
    pub team_name: Option<String>,
    pub can_edit: bool,
}

/// Both policies available to the authenticated user.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct TaskSettings {
    pub personal: TaskCompletionSettings,
    pub team: Option<TaskCompletionSettings>,
}

/// Stored values and current membership used for domain authorization.
pub struct TaskSettingsFacts {
    pub personal_enabled: bool,
    pub team_enabled: Option<bool>,
    pub team_id: Option<Uuid>,
    pub team_name: Option<String>,
    pub role: Option<TeamRole>,
}

/// Refusal or storage failure from the completion settings use case.
#[derive(Debug, thiserror::Error)]
pub enum TaskSettingsError {
    #[error("user not found")]
    NotFound,
    #[error("only authorized people can update task completion settings")]
    Forbidden,
    #[error("task settings scope or membership changed; reload settings")]
    Conflict,
    #[error("task settings storage failed: {0}")]
    Storage(#[from] anyhow::Error),
}

/// Persistence for one authenticated user's personal and current-team policies.
pub trait TaskSettingsRepository: Send + Sync + 'static {
    /// Load personal settings and the current membership, if any.
    fn load(
        &self,
        user: &str,
    ) -> impl Future<Output = anyhow::Result<Option<TaskSettingsFacts>>> + Send;
    /// Recheck the selected team and role in the write transaction.
    fn update(
        &self,
        user: &str,
        scope: TaskSettingsScope,
        team_id: Option<Uuid>,
        enabled: bool,
    ) -> impl Future<Output = Result<bool, TaskSettingsError>> + Send;
}

/// Authorizes policy changes independently of HTTP or storage.
pub struct TaskSettingsService<R> {
    repository: R,
}

impl<R: TaskSettingsRepository> TaskSettingsService<R> {
    /// Construct the use case over its persistence port.
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    /// Load both policies and derive edit capabilities for the caller.
    #[tracing::instrument(name = "tasks.settings.read", skip_all, err)]
    pub async fn read(
        &self,
        user: &str,
        program_run: bool,
    ) -> Result<TaskSettings, TaskSettingsError> {
        let facts = self
            .repository
            .load(user)
            .await?
            .ok_or(TaskSettingsError::NotFound)?;
        Ok(TaskSettings {
            personal: TaskCompletionSettings {
                prevent_completing_blocked_tasks: facts.personal_enabled,
                scope: TaskSettingsScope::Personal,
                team_id: None,
                team_name: None,
                can_edit: !program_run,
            },
            team: facts.team_id.map(|team_id| TaskCompletionSettings {
                prevent_completing_blocked_tasks: facts.team_enabled.unwrap_or(false),
                scope: TaskSettingsScope::Team,
                team_id: Some(team_id),
                team_name: facts.team_name,
                can_edit: !program_run
                    && matches!(facts.role, Some(TeamRole::Owner | TeamRole::Admin)),
            }),
        })
    }

    /// The client supplies the displayed scope and team; the write rechecks membership.
    #[tracing::instrument(name = "tasks.settings.update", skip_all, fields(?scope, enabled), err)]
    pub async fn patch(
        &self,
        user: &str,
        program_run: bool,
        scope: TaskSettingsScope,
        team_id: Option<Uuid>,
        enabled: bool,
    ) -> Result<TaskSettings, TaskSettingsError> {
        if program_run {
            return Err(TaskSettingsError::Forbidden);
        }
        let current = self.read(user, program_run).await?;
        let selected = match scope {
            TaskSettingsScope::Personal => &current.personal,
            TaskSettingsScope::Team => current.team.as_ref().ok_or(TaskSettingsError::Conflict)?,
        };
        if selected.team_id != team_id {
            return Err(TaskSettingsError::Conflict);
        }
        if !selected.can_edit {
            return Err(TaskSettingsError::Forbidden);
        }
        if !self
            .repository
            .update(user, scope, team_id, enabled)
            .await?
        {
            return Err(TaskSettingsError::Conflict);
        }
        self.read(user, program_run).await
    }
}

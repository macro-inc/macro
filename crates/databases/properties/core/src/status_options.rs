//! Editing a personal or team Status catalog: create, rename, recolor,
//! reorder and archive its options. Gated by `enable-custom-task-statuses`
//! until the status catalog switch has run.

#[cfg(test)]
mod test;

use feature_flags_core::{FeatureFlags, Flag, flags};
use macro_user_id::user_id::MacroUserIdStr;
use properties_types::api::is_valid_hex_color;
use properties_types::service::property_option::PropertyOption;
use serde::Deserialize;
use system_properties_core::model::StatusCategory;
use uuid::Uuid;

/// The rollout gate for custom statuses.
pub const CUSTOM_TASK_STATUSES_FLAG: Flag = flags::ENABLE_CUSTOM_TASK_STATUSES;

/// Active custom statuses (options with no source) a catalog may hold.
pub const MAX_CUSTOM_STATUSES: i64 = 50;

/// Longest status name, in characters.
const MAX_NAME_CHARS: usize = 100;

/// The catalog a write edits: the caller's own, or their team's when
/// `team_id` is set (owners and admins only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusCatalog {
    Personal,
    Team(Uuid),
}

impl StatusCatalog {
    fn of(team_id: Option<Uuid>) -> Self {
        team_id.map_or(Self::Personal, Self::Team)
    }
}

/// Add a status to a catalog.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateStatusOptionRequest {
    /// Chosen by the client, so a retried create returns the status it made.
    pub id: Uuid,
    /// The team's catalog; omitted for the caller's own.
    #[serde(default)]
    pub team_id: Option<Uuid>,
    pub name: String,
    /// One of backlog, unstarted, started, completed, canceled. Fixed once
    /// created.
    pub group: String,
    /// `#RRGGBB`; omitted to use the group's color.
    #[serde(default)]
    pub color: Option<String>,
}

/// Rename or recolor a status. Omitted fields keep their value.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateStatusOptionRequest {
    /// For a built-in status, the team's catalog whose copy to edit; omitted
    /// for the caller's own. Ignored for a catalog's own status.
    #[serde(default)]
    pub team_id: Option<Uuid>,
    #[serde(default)]
    pub name: Option<String>,
    /// `#RRGGBB`, or an empty string to use the group's color again.
    #[serde(default)]
    pub color: Option<String>,
}

/// The new order of a catalog's statuses: each listed status takes its
/// position as its display order; statuses not listed keep theirs. A built-in
/// status stands for the catalog's copy of it.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct ReorderStatusOptionsRequest {
    /// The team's catalog; omitted for the caller's own.
    #[serde(default)]
    pub team_id: Option<Uuid>,
    /// Every active status of the catalog, each once, in the new order.
    pub option_ids: Vec<Uuid>,
}

/// What a storage write found.
#[derive(Debug)]
pub enum StatusWriteOutcome {
    Done(PropertyOption),
    /// No active status with that id in a catalog the caller edits.
    NotFound,
    /// Another status of the catalog has the name.
    DuplicateName,
    /// The id belongs to another option.
    IdTaken,
    /// The catalog holds [`MAX_CUSTOM_STATUSES`] active custom statuses.
    LimitReached,
    /// The status is its catalog's last active one in a group that needs one
    /// (unstarted, completed).
    LastInGroup,
}

/// Refusal or storage failure.
#[derive(Debug, thiserror::Error)]
pub enum StatusOptionsError {
    #[error("status not found")]
    NotFound,
    /// `enable-custom-task-statuses` is off for the caller.
    #[error("custom task statuses are not enabled for this team")]
    FeatureDisabled,
    #[error("only team owners and admins can edit the team's statuses")]
    Forbidden,
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Conflict(&'static str),
    #[error("status storage failed: {0}")]
    Storage(#[from] anyhow::Error),
}

/// Persistence for Status catalogs. Each write runs in one transaction that
/// locks its catalog and checks the caller may edit it.
pub trait StatusOptionsRepository: Send + Sync + 'static {
    /// Whether `user` may edit `catalog`: always their own; a team's when
    /// they own or administer it.
    fn can_edit(
        &self,
        user: &str,
        catalog: StatusCatalog,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;

    /// The catalog a Status option belongs to, when that is `user`'s own or
    /// a team's; `None` for a built-in option or another person's.
    fn catalog_of(
        &self,
        user: &str,
        option_id: Uuid,
    ) -> impl Future<Output = anyhow::Result<Option<StatusCatalog>>> + Send;

    /// Whether `option_id` is a built-in Status option. Editing one edits a
    /// catalog's copy of it, after copying every built-in into the catalog
    /// (its switch) if this is the catalog's first such edit.
    fn is_built_in(&self, option_id: Uuid) -> impl Future<Output = anyhow::Result<bool>> + Send;

    fn create(
        &self,
        user: &str,
        catalog: StatusCatalog,
        id: Uuid,
        name: &str,
        group: StatusCategory,
        color: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<StatusWriteOutcome>> + Send;

    /// `None` keeps a field; an empty color clears it. A built-in id edits
    /// the catalog's copy.
    fn update(
        &self,
        user: &str,
        catalog: StatusCatalog,
        option_id: Uuid,
        name: Option<&str>,
        color: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<StatusWriteOutcome>> + Send;

    /// False, changing nothing, unless the ids are every active status of
    /// the catalog, each once. A built-in id stands for the catalog's copy.
    fn reorder(
        &self,
        user: &str,
        catalog: StatusCatalog,
        option_ids: &[Uuid],
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;

    fn archive(
        &self,
        user: &str,
        catalog: StatusCatalog,
        option_id: Uuid,
    ) -> impl Future<Output = anyhow::Result<StatusWriteOutcome>> + Send;
}

/// Validates and authorizes catalog edits.
pub struct StatusOptionsService<R, F> {
    repository: R,
    flags: F,
}

impl<R: StatusOptionsRepository, F: FeatureFlags> StatusOptionsService<R, F> {
    pub fn new(repository: R, flags: F) -> Self {
        Self { repository, flags }
    }

    #[tracing::instrument(name = "tasks.statuses.create", skip_all, fields(option_id = %request.id, team = request.team_id.is_some()), err)]
    pub async fn create(
        &self,
        user: &MacroUserIdStr<'_>,
        request: &CreateStatusOptionRequest,
    ) -> Result<PropertyOption, StatusOptionsError> {
        let catalog = StatusCatalog::of(request.team_id);
        self.authorize(user, catalog).await?;
        let name = valid_name(&request.name)?;
        let group = StatusCategory::from_group(&request.group).ok_or_else(|| {
            StatusOptionsError::Invalid(format!("unknown status group: {}", request.group))
        })?;
        let color = valid_color(request.color.as_deref())?;
        let outcome = self
            .repository
            .create(user.as_ref(), catalog, request.id, name, group, color)
            .await?;
        written(outcome)
    }

    #[tracing::instrument(name = "tasks.statuses.update", skip_all, fields(option_id = %option_id), err)]
    pub async fn update(
        &self,
        user: &MacroUserIdStr<'_>,
        option_id: Uuid,
        request: &UpdateStatusOptionRequest,
    ) -> Result<PropertyOption, StatusOptionsError> {
        let catalog = self
            .authorize_option(user, option_id, request.team_id)
            .await?;
        let name = request.name.as_deref().map(valid_name).transpose()?;
        let color = match request.color.as_deref() {
            Some("") => Some(""),
            color => valid_color(color)?,
        };
        let outcome = self
            .repository
            .update(user.as_ref(), catalog, option_id, name, color)
            .await?;
        written(outcome)
    }

    #[tracing::instrument(name = "tasks.statuses.reorder", skip_all, fields(count = request.option_ids.len(), team = request.team_id.is_some()), err)]
    pub async fn reorder(
        &self,
        user: &MacroUserIdStr<'_>,
        request: &ReorderStatusOptionsRequest,
    ) -> Result<(), StatusOptionsError> {
        let catalog = StatusCatalog::of(request.team_id);
        self.authorize(user, catalog).await?;
        if !self
            .repository
            .reorder(user.as_ref(), catalog, &request.option_ids)
            .await?
        {
            return Err(StatusOptionsError::NotFound);
        }
        Ok(())
    }

    /// Archiving an archived status returns it unchanged. For a built-in,
    /// `team_id` names the catalog whose copy to archive; `None` is the
    /// caller's own.
    #[tracing::instrument(name = "tasks.statuses.archive", skip_all, fields(option_id = %option_id, team = team_id.is_some()), err)]
    pub async fn archive(
        &self,
        user: &MacroUserIdStr<'_>,
        option_id: Uuid,
        team_id: Option<Uuid>,
    ) -> Result<PropertyOption, StatusOptionsError> {
        let catalog = self.authorize_option(user, option_id, team_id).await?;
        let outcome = self
            .repository
            .archive(user.as_ref(), catalog, option_id)
            .await?;
        written(outcome)
    }

    /// Refuses a caller without the flag, then one who may not edit
    /// `catalog`.
    async fn authorize(
        &self,
        user: &MacroUserIdStr<'_>,
        catalog: StatusCatalog,
    ) -> Result<(), StatusOptionsError> {
        self.require_enabled(user).await?;
        if !self.repository.can_edit(user.as_ref(), catalog).await? {
            return Err(StatusOptionsError::Forbidden);
        }
        Ok(())
    }

    /// Custom statuses are off for a caller without the flag, so every edit
    /// says so instead of answering as if the status were missing.
    async fn require_enabled(&self, user: &MacroUserIdStr<'_>) -> Result<(), StatusOptionsError> {
        let enabled = match self.flags.load(user).await {
            Ok(flags) => flags.is_enabled(CUSTOM_TASK_STATUSES_FLAG),
            Err(error) => {
                tracing::warn!(error = ?error, "failed to load the custom statuses flag; it stays off");
                false
            }
        };
        if !enabled {
            return Err(StatusOptionsError::FeatureDisabled);
        }
        Ok(())
    }

    /// The catalog an edit of `option_id` changes: the option's own, or for
    /// a built-in, the catalog `team_id` names.
    async fn authorize_option(
        &self,
        user: &MacroUserIdStr<'_>,
        option_id: Uuid,
        team_id: Option<Uuid>,
    ) -> Result<StatusCatalog, StatusOptionsError> {
        self.require_enabled(user).await?;
        let catalog = match self.repository.catalog_of(user.as_ref(), option_id).await? {
            Some(catalog) => catalog,
            None if self.repository.is_built_in(option_id).await? => StatusCatalog::of(team_id),
            None => return Err(StatusOptionsError::NotFound),
        };
        self.authorize(user, catalog).await?;
        Ok(catalog)
    }
}

fn written(outcome: StatusWriteOutcome) -> Result<PropertyOption, StatusOptionsError> {
    match outcome {
        StatusWriteOutcome::Done(option) => Ok(option),
        StatusWriteOutcome::NotFound => Err(StatusOptionsError::NotFound),
        StatusWriteOutcome::DuplicateName => Err(StatusOptionsError::Conflict(
            "a status with this name already exists",
        )),
        StatusWriteOutcome::IdTaken => {
            Err(StatusOptionsError::Conflict("status id is already in use"))
        }
        StatusWriteOutcome::LimitReached => Err(StatusOptionsError::Conflict(
            "a catalog holds at most 50 custom statuses",
        )),
        StatusWriteOutcome::LastInGroup => Err(StatusOptionsError::Conflict(
            "a catalog needs an unstarted and a completed status",
        )),
    }
}

fn valid_name(name: &str) -> Result<&str, StatusOptionsError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(StatusOptionsError::Invalid(
            "status name cannot be empty".into(),
        ));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(StatusOptionsError::Invalid(format!(
            "status name is longer than {MAX_NAME_CHARS} characters"
        )));
    }
    Ok(name)
}

fn valid_color(color: Option<&str>) -> Result<Option<&str>, StatusOptionsError> {
    match color {
        Some(color) if !is_valid_hex_color(color) => Err(StatusOptionsError::Invalid(
            "color must be a hex string like #RRGGBB".into(),
        )),
        color => Ok(color),
    }
}

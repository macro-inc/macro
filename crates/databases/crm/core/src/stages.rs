//! A team's default stages: the stages its new pipelines start with, edited
//! in CRM settings behind the team's `edit_stages_role`. Changing them changes
//! no existing pipeline and no company.

use std::collections::{HashMap, HashSet};

use entity_access_core::models::MemberTeamRole;
use serde::{Deserialize, Serialize};
use system_properties_core::model::StageOption;
use uuid::Uuid;

use crate::{
    auth::CrmTeamReceipt,
    model::{CrmError, CrmTeamSettings, CrmTeamSettingsPatch},
};

#[cfg(test)]
mod test;

/// Name of the team-scoped definition that customized teams' companies hold
/// their own Stage on; `Stage` is reserved by a trigger. Nothing writes its
/// options since the stage list moved to the team's default stages.
pub use system_properties_core::CRM_TEAM_STAGE_DEFINITION_NAME;

/// Maximum stages in one pipeline.
pub const MAX_STAGES: usize = 50;

/// Maximum stage label length.
pub const MAX_STAGE_LABEL_CHARS: usize = 100;

/// Macro's default stages, in order; a team without its own uses these.
const MACRO_STAGES: [StageOption; 7] = [
    StageOption::Lead,
    StageOption::Qualified,
    StageOption::Demo,
    StageOption::Trial,
    StageOption::Negotiation,
    StageOption::Customer,
    StageOption::Churned,
];

/// One default stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamStage {
    /// Stable id, kept through renames and moves.
    pub id: Uuid,
    /// Display label.
    pub label: String,
}

/// A team's default stages, in pipeline order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultStages {
    /// Whether the team chose its own; otherwise these are Macro's.
    pub customized: bool,
    /// Stages first to last.
    pub stages: Vec<TeamStage>,
}

impl DefaultStages {
    /// The default stages a team stored, Macro's when it stored none.
    pub fn from_stored(stored: Option<Vec<TeamStage>>) -> Self {
        match stored {
            Some(stages) => Self {
                customized: true,
                stages,
            },
            None => Self {
                customized: false,
                stages: macro_stages(),
            },
        }
    }

    /// The labels a new pipeline's Stage field starts with.
    pub fn labels(self) -> Vec<String> {
        self.stages.into_iter().map(|stage| stage.label).collect()
    }
}

/// Macro's default stages, identified by the system Stage options.
fn macro_stages() -> Vec<TeamStage> {
    MACRO_STAGES
        .iter()
        .map(|option| TeamStage {
            id: option.uuid(),
            label: option.display_value().to_owned(),
        })
        .collect()
}

/// One requested stage: an existing id to keep, or `None` to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageInput {
    /// Existing stage id, or `None` for a new stage.
    pub id: Option<Uuid>,
    /// Label after the update.
    pub label: String,
}

/// Outbound port over the stages a team's new pipelines start with.
pub trait DefaultStageStore: Send + Sync + 'static {
    /// The team's default stages, `None` while it uses Macro's.
    fn default_stages(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<Option<Vec<TeamStage>>, CrmError>> + Send;
}

/// The team's CRM settings, as the stage service needs them.
pub trait TeamSettingsStore: Send + Sync + 'static + super::auth::CrmMemberAccess {
    /// The team's CRM settings, defaults when no row exists.
    fn read_team_settings(
        &self,
        team_id: &Uuid,
    ) -> impl Future<Output = Result<CrmTeamSettings, CrmError>> + Send;

    /// Field-wise partial update of the team's CRM settings.
    fn patch_team_settings(
        &self,
        team_id: &Uuid,
        patch: &CrmTeamSettingsPatch,
    ) -> impl Future<Output = Result<CrmTeamSettings, CrmError>> + Send;
}

/// A team's default stages: read by any member with CRM access, changed
/// under the team's `edit_stages_role`.
pub trait CrmStageService: Send + Sync + 'static {
    /// The team's default stages, Macro's when it has none of its own.
    fn default_stages(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<DefaultStages, CrmError>> + Send;

    /// Replace the team's default stages, keeping the ids it names.
    fn replace_stages(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        stages: Vec<StageInput>,
    ) -> impl Future<Output = Result<DefaultStages, CrmError>> + Send;

    /// Go back to Macro's default stages.
    fn reset_stages(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;
}

/// [`CrmStageService`] over the team's CRM settings.
#[derive(Clone, Debug)]
pub struct CrmStageServiceImpl<TS> {
    team_settings: TS,
}

impl<TS: TeamSettingsStore> CrmStageServiceImpl<TS> {
    /// Create the service.
    pub fn new(team_settings: TS) -> Self {
        Self { team_settings }
    }

    async fn require_edit_stages_role(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<CrmTeamSettings, CrmError> {
        access.check_access(&self.team_settings).await?;
        let settings = self
            .team_settings
            .read_team_settings(&access.team_id())
            .await?;
        if access.satisfies_permission_role(settings.edit_stages_role) {
            Ok(settings)
        } else {
            Err(CrmError::StageEditRoleRequired(settings.edit_stages_role))
        }
    }

    /// Write `stages` and `closed`, skipping fields that already match.
    async fn write_stage_settings(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        settings: &CrmTeamSettings,
        stages: Option<Vec<TeamStage>>,
        closed: Option<Vec<Uuid>>,
    ) -> Result<(), CrmError> {
        let patch = CrmTeamSettingsPatch {
            default_stages: (settings.default_stages != stages).then_some(stages),
            closed_stage_ids: (settings.closed_stage_ids != closed).then_some(closed),
            ..Default::default()
        };
        if patch.default_stages.is_none() && patch.closed_stage_ids.is_none() {
            return Ok(());
        }
        self.team_settings
            .patch_team_settings(&access.team_id(), &patch)
            .await?;
        Ok(())
    }
}

fn validate_stage_inputs(stages: Vec<StageInput>) -> Result<Vec<StageInput>, CrmError> {
    if stages.is_empty() {
        return Err(CrmError::InvalidRequest(
            "at least one stage is required".into(),
        ));
    }
    if stages.len() > MAX_STAGES {
        return Err(CrmError::InvalidRequest(format!(
            "a pipeline can have at most {MAX_STAGES} stages"
        )));
    }

    let mut seen_labels = HashSet::with_capacity(stages.len());
    let mut seen_ids = HashSet::with_capacity(stages.len());
    let mut normalized = Vec::with_capacity(stages.len());
    for stage in stages {
        let label = stage.label.trim().to_string();
        if label.is_empty() {
            return Err(CrmError::InvalidRequest(
                "stage labels must not be blank".into(),
            ));
        }
        if label.chars().count() > MAX_STAGE_LABEL_CHARS {
            return Err(CrmError::InvalidRequest(format!(
                "stage labels must be at most {MAX_STAGE_LABEL_CHARS} characters"
            )));
        }
        if !seen_labels.insert(label.to_lowercase()) {
            return Err(CrmError::InvalidRequest(format!(
                "duplicate stage label: {label}"
            )));
        }
        if let Some(id) = stage.id
            && !seen_ids.insert(id)
        {
            return Err(CrmError::InvalidRequest(format!(
                "stage {id} appears more than once"
            )));
        }
        normalized.push(StageInput {
            id: stage.id,
            label,
        });
    }
    Ok(normalized)
}

impl<TS: TeamSettingsStore> CrmStageService for CrmStageServiceImpl<TS> {
    #[tracing::instrument(skip(self, access), err)]
    async fn default_stages(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<DefaultStages, CrmError> {
        access.check_access(&self.team_settings).await?;
        let settings = self
            .team_settings
            .read_team_settings(&access.team_id())
            .await?;
        Ok(DefaultStages::from_stored(settings.default_stages))
    }

    #[tracing::instrument(skip(self, access, stages), err)]
    async fn replace_stages(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        stages: Vec<StageInput>,
    ) -> Result<DefaultStages, CrmError> {
        let settings = self.require_edit_stages_role(access).await?;
        let requested = validate_stage_inputs(stages)?;

        let Some(current) = &settings.default_stages else {
            if let Some(stage) = requested.iter().find(|stage| stage.id.is_some()) {
                return Err(CrmError::InvalidRequest(format!(
                    "stage {} does not exist: the team has no custom stages yet",
                    stage.id.unwrap_or_default()
                )));
            }
            let stages: Vec<TeamStage> = requested
                .into_iter()
                .map(|stage| TeamStage {
                    id: macro_uuid::generate_uuid_v7(),
                    label: stage.label,
                })
                .collect();
            // Closed ids named Macro's stages, which the team no longer uses.
            self.write_stage_settings(access, &settings, Some(stages.clone()), None)
                .await?;
            return Ok(DefaultStages {
                customized: true,
                stages,
            });
        };

        let existing: HashMap<Uuid, &TeamStage> =
            current.iter().map(|stage| (stage.id, stage)).collect();
        if let Some(unknown) = requested
            .iter()
            .filter_map(|stage| stage.id)
            .find(|id| !existing.contains_key(id))
        {
            return Err(CrmError::InvalidRequest(format!(
                "stage {unknown} is not one of the team's default stages"
            )));
        }
        let stages: Vec<TeamStage> = requested
            .into_iter()
            .map(|stage| TeamStage {
                id: stage.id.unwrap_or_else(macro_uuid::generate_uuid_v7),
                label: stage.label,
            })
            .collect();
        let closed = settings.closed_stage_ids.as_ref().map(|closed| {
            closed
                .iter()
                .copied()
                .filter(|id| stages.iter().any(|stage| stage.id == *id))
                .collect()
        });
        self.write_stage_settings(access, &settings, Some(stages.clone()), closed)
            .await?;
        Ok(DefaultStages {
            customized: true,
            stages,
        })
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn reset_stages(&self, access: &CrmTeamReceipt<MemberTeamRole>) -> Result<(), CrmError> {
        let settings = self.require_edit_stages_role(access).await?;
        self.write_stage_settings(access, &settings, None, None)
            .await
    }
}

/// [`CrmStageService`] that panics on every call.
#[derive(Clone, Debug)]
pub struct NoOpCrmStageService;

impl CrmStageService for NoOpCrmStageService {
    async fn default_stages(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<DefaultStages, CrmError> {
        unimplemented!("NoOpCrmStageService.default_stages")
    }

    async fn replace_stages(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _stages: Vec<StageInput>,
    ) -> Result<DefaultStages, CrmError> {
        unimplemented!("NoOpCrmStageService.replace_stages")
    }

    async fn reset_stages(&self, _access: &CrmTeamReceipt<MemberTeamRole>) -> Result<(), CrmError> {
        unimplemented!("NoOpCrmStageService.reset_stages")
    }
}

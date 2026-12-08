use utoipa::OpenApi;

#[expect(
    unused_imports,
    reason = "utoipa path macros require these generated symbols in scope"
)]
use crate::axum_router::{
    __path_check_action, __path_create_action, __path_delete_action, __path_detach_action,
    __path_execute_action, __path_get_action, __path_get_run_cascade, __path_health,
    __path_list_actions, __path_list_history, __path_set_action_enabled, __path_set_appearance,
    __path_spawn_sub_routine, __path_update_action, RoutineAppsCode, RoutineAppsErrorBody,
    RoutineLimitCode, RoutineLimitErrorBody, ScheduledActionResponse, SetScheduledActionEnabled,
};
#[expect(
    unused_imports,
    reason = "utoipa path macros require these generated symbols in scope"
)]
use crate::draft_job_router::{
    __path_discard_draft_job, __path_get_draft_job, __path_list_draft_jobs, __path_start_draft_job,
};
#[expect(
    unused_imports,
    reason = "utoipa path macros require these generated symbols in scope"
)]
use crate::draft_router::__path_draft_routine;
#[expect(
    unused_imports,
    reason = "utoipa path macros require these generated symbols in scope"
)]
use crate::template_router::{
    __path_activate_template, __path_get_template, __path_share_template, __path_unshare_template,
};
#[expect(
    unused_imports,
    reason = "utoipa path macros require these generated symbols in scope"
)]
use crate::usage_router::{__path_routine_usage, __path_routines_usage, __path_run_usage};

use entity_kind::{AppearanceColor, AppearanceIcon, EntityAppearance};
use scheduled_action_core::event_trigger::{
    ActionTrigger, EventFilter, EventFilters, EventName, GithubSelectorInput,
    PayloadConditionInput, PayloadScalar, PropertySelector,
};
use scheduled_action_core::models::{
    ActionConfiguration, ActionConfigurationUpdate, ActionExecutionRecord, ActionKind,
    ExecutionResource, ExecutionResourceType, ExecutionResult, InProgressExecution, Schedule,
    ScheduledAction, ScheduledActionUpdate,
};
use shared_types::response::EmptyResponse;
use {ai_billing_core::PlanTier, ai_billing_inbound::admission::AiAdmissionErrorBody};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "scheduled_action",
        description = "API for managing scheduled actions",
        terms_of_service = "https://macro.com/terms",
    ),
    paths(
        crate::axum_router::health,
        crate::axum_router::list_actions,
        crate::axum_router::get_action,
        crate::axum_router::create_action,
        crate::axum_router::check_action,
        crate::axum_router::spawn_sub_routine,
        crate::axum_router::update_action,
        crate::axum_router::set_action_enabled,
        crate::axum_router::set_appearance,
        crate::axum_router::delete_action,
        crate::axum_router::detach_action,
        crate::axum_router::execute_action,
        crate::axum_router::stop_run,
        crate::axum_router::get_run_cascade,
        crate::axum_router::list_history,
        crate::axum_router::list_code_upgrades,
        crate::axum_router::list_unusable_items,
        crate::axum_router::catalog,
        crate::draft_router::draft_routine,
        crate::draft_job_router::start_draft_job,
        crate::draft_job_router::list_draft_jobs,
        crate::draft_job_router::get_draft_job,
        crate::draft_job_router::discard_draft_job,
        crate::suggestion_router::list_suggestions,
        crate::suggestion_router::review_suggestions,
        crate::suggestion_router::retire_suggestion,
        crate::suggestion_router::dismiss_suggestion,
        crate::suggestion_router::suggest_routine,
        crate::template_router::share_template,
        crate::template_router::get_template,
        crate::template_router::unshare_template,
        crate::template_router::activate_template,
        crate::usage_router::run_usage,
        crate::usage_router::routine_usage,
        crate::usage_router::routines_usage,
    ),
    components(
        schemas(
            AiAdmissionErrorBody,
            PlanTier,
            RoutineLimitCode,
            RoutineLimitErrorBody,
            RoutineAppsCode,
            RoutineAppsErrorBody,
            crate::axum_router::CascadeRefusedBody,
            crate::axum_router::CascadeRefusedCode,
            scheduled_action_core::models::RunCascadeResponse,
            scheduled_action_core::models::CascadeRunResponse,
            scheduled_action_core::models::CascadeRunRoutine,
            scheduled_action_core::models::CascadeRunOutcome,
            scheduled_action_core::models::BlockedRun,
            scheduled_action_core::models::RunCascade,
            scheduled_action_core::models::RunStart,
            scheduled_action_core::models::RunInfo,
            scheduled_action_core::cascade::BlockReason,
            scheduled_action_core::cascade::CascadeVia,
            scheduled_action_core::cascade::CausedBy,
            scheduled_action_core::cascade::AutomatedRuns,
            crate::axum_router::ExecutionRecordResponse,
            scheduled_action_core::models::SubRoutine,
            scheduled_action_core::models::CreatedRoutine,
            scheduled_action_core::catalog::CatalogEntry,
            routine_program::Surface,
            routine_program::NamedItemKind,
            scheduled_action_core::suggestions::model::RoutineSuggestions,
            scheduled_action_core::suggestions::model::RoutineSuggestion,
            scheduled_action_core::suggestions::model::SuggestedPick,
            scheduled_action_core::suggestions::model::SuggestionFrom,
            scheduled_action_core::suggestions::model::GenerationStatus,
            scheduled_action_core::suggestions::model::SuggestRequest,
            scheduled_action_core::suggestions::model::SuggestOutcome,
            scheduled_action_core::suggestions::model::SuggestionReview,
            scheduled_action_core::suggestions::model::ReviewedSuggestion,
            scheduled_action_core::suggestions::state::RoutineSuggestionState,
            scheduled_action_core::suggestions::model::RetireSuggestion,
            crate::draft_router::DraftRoutineRequest,
            scheduled_action_core::drafts::DraftRequest,
            scheduled_action_core::drafts::RoutineSoFar,
            scheduled_action_core::drafts::StepKind,
            scheduled_action_core::drafts::DraftContext,
            scheduled_action_core::drafts::Draft,
            scheduled_action_core::drafts::DraftedRoutine,
            scheduled_action_core::drafts::DraftedStep,
            scheduled_action_core::drafts::StepProblem,
            scheduled_action_core::drafts::DraftCreated,
            crate::draft_job_router::StartDraftJobRequest,
            scheduled_action_core::drafts::jobs::DraftJob,
            scheduled_action_core::drafts::jobs::DraftJobState,
            scheduled_action_core::drafts::jobs::DraftAsked,
            scheduled_action_core::drafts::jobs::DraftKind,
            scheduled_action_core::drafts::jobs::DraftUpdate,
            scheduled_action_core::drafts::jobs::DraftUpdateState,
            scheduled_action_core::drafts::progress::DraftJobProgress,
            scheduled_action_core::drafts::progress::DraftStage,
            scheduled_action_core::drafts::progress::CheckSummary,
            scheduled_action_core::drafts::progress::StepTitle,
            scheduled_action_core::code_upgrade::CodeUpgrade,
            scheduled_action_core::knob_entities::UnusableKnob,
            scheduled_action_core::code_upgrade::UpgradeOutcome,
            ScheduledAction,
            EntityAppearance, AppearanceIcon, AppearanceColor,
            ScheduledActionResponse,
            ActionConfiguration,
            ActionConfigurationUpdate,
            scheduled_action_core::models::RoutineCheck,
            scheduled_action_core::models::CheckedStepProblems,
            scheduled_action_core::models::CreatedItem,
            crate::axum_router::CheckRoutineRequest,
            ActionTrigger,
            scheduled_action_core::event_trigger::RoutineTrigger,
            scheduled_action_core::event_trigger::RoutineTriggers,
            EventFilter,
            EventFilters,
            EventName,
            GithubSelectorInput,
            PayloadConditionInput,
            PayloadScalar,
            PropertySelector,
            SetScheduledActionEnabled,
            Schedule,
            ActionKind,
            ExecutionResource,
            ExecutionResourceType,
            ExecutionResult,
            InProgressExecution,
            ActionExecutionRecord,
            ScheduledActionUpdate,
            EmptyResponse,
            scheduled_action_core::templates::RoutineTemplate,
            scheduled_action_core::templates::ShareRoutineTemplate,
            scheduled_action_core::templates::TemplateVariable,
            scheduled_action_core::templates::VariableFill,
            crate::usage_router::RunUsageRequest,
            crate::usage_router::RoutinesUsageRequest,
            scheduled_action_core::usage::UsageSource,
            scheduled_action_core::usage::UsageTotals,
            scheduled_action_core::usage::RunUsage,
            scheduled_action_core::usage::RunUsagePart,
            scheduled_action_core::usage::RoutineUsageSummary,
            scheduled_action_core::usage::RoutineUsageTotal,
            scheduled_action_core::usage::ListedRoutineUsage,
            scheduled_action_core::usage::StepUsage,
            scheduled_action_core::usage::ModelUsage,
            scheduled_action_core::usage::DayUsage,
            scheduled_action_core::usage::RunTotal,
            scheduled_action_core::usage::RoutinesUsage,
            routine_program::AgentTask,
            routine_program::AgentSelection,
            routine_program::RoutineModelId,
            routine_program::CodeIdentity,
            routine_program::RoutineTask,
            routine_program::RoutineProgram,
            routine_program::Step,
            routine_program::CodeStep,
            routine_program::AgentStep,
            routine_program::Knob,
            routine_program::SubRoutineDefinition,
            routine_program::SubRoutineTrigger,
            routine_program::RoutineInput,
            routine_program::InputKind,
            scheduled_action_core::models::SpawnSubRoutine,
        ),
    ),
    tags(
        (name = "scheduled actions", description = "Scheduled action service")
    )
)]
pub struct ApiDoc;

#[cfg(test)]
mod test;

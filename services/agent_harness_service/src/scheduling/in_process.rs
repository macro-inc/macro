//! In-process [`routines_core::RoutineService`] over the harness's own
//! [`ScheduledActionService`] and [`EntityAccessService`].
//!
//! Mirrors `routines_outbound::RoutineClient` plus
//! `scheduled_action_inbound::axum_router` without loopback HTTP overhead:
//! access-receipt authorization, request/response validation and size bounds,
//! `Requester::Program` identity policy, 30-second deadlines, exhaustive error
//! mapping, and content-free tracing spans.

use std::{
    future::Future,
    io,
    sync::{Arc, OnceLock},
    time::Duration,
};

use agent_session_core::routines::RoutineSessionError;
use agent_tools::RoutineToolContext;
use ai_billing_core::AiAdmissionError;
use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use entity_access_core::{
    models::{
        AccessError, EditAccessLevel, EntityAccessReceipt, EntityType, OwnerAccessLevel,
        RequiredPermission, ViewAccessLevel,
    },
    ports::EntityAccessService,
};
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::CreationPrincipal;
use routines_core::{
    RoutineConfiguration, RoutineDetails, RoutineInfo, RoutineRunStarted, RoutineService,
};
use scheduled_action_core::{
    code_check::CodeCheckError,
    drafts::{InvalidDraft, jobs::DraftJobError},
    models::{
        ActionConfiguration, ActionConfigurationUpdate, ActionPolicyError, AlreadyRunningError,
        ListScope, OwnerNotUserError, Requester, RoutineAppsError, RunCaller, ScheduledAction,
    },
    ports::ScheduledActionService,
    target_validation::TargetValidationError,
    templates::TemplateInputError,
    usage::UsageRequestError,
};
use scheduled_action_inbound::axum_router::{ExecutionRecordResponse, ScheduledActionResponse};
use serde_json::Value;
use tracing::Instrument as _;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Matches `routines_outbound::RoutineClient`'s complete-request deadline.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Matches Axum's default 2 MiB JSON request limit on `/scheduled-actions`.
pub(crate) const MAX_REQUEST_BYTES: usize = 2 * 1024 * 1024;
/// Matches `routines_outbound::RoutineClient`'s 2 MiB response cap.
pub(crate) const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
/// Matches `routines_outbound::RoutineClient`'s rejection reason cap.
const MAX_REASON_BYTES: usize = 300;
/// Matches `routines_outbound::RoutineClient::read`'s history limit.
const MAX_HISTORY_RUNS: usize = 50;

/// Counting sink that stops as soon as serialized JSON exceeds `limit` bytes,
/// avoiding buffering oversized payloads.
struct BoundedCounter {
    len: usize,
    limit: usize,
}

impl io::Write for BoundedCounter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.len = self.len.saturating_add(buf.len());
        if self.len > self.limit {
            return Err(io::Error::other("payload exceeds size limit"));
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Returns `Ok(true)` if serialized JSON exceeds `limit` bytes, `Ok(false)` if
/// it fits, and `Err` if serialization itself fails.
fn check_json_limit(value: &impl serde::Serialize, limit: usize) -> Result<bool> {
    let mut counter = BoundedCounter { len: 0, limit };
    match serde_json::to_writer(&mut counter, value) {
        Ok(()) => Ok(false),
        Err(_) if counter.len > counter.limit => Ok(true),
        Err(error) => Err(error.into()),
    }
}

fn ensure_request_within_limit(value: &impl serde::Serialize) -> Result<()> {
    match check_json_limit(value, MAX_REQUEST_BYTES) {
        Ok(false) => Ok(()),
        Ok(true) => Err(invalid_routine("request payload exceeds size limit")),
        Err(error) => Err(invalid_routine(&error.to_string())),
    }
}

fn ensure_response_within_limit(value: &impl serde::Serialize) -> Result<()> {
    match check_json_limit(value, MAX_RESPONSE_BYTES) {
        Ok(false) => Ok(()),
        Ok(true) => bail!("Routine response is too large."),
        Err(error) => Err(error).context("Invalid routine service response"),
    }
}

/// Narrow subset of [`EntityAccessService`] used by [`InProcessRoutineService`].
pub(crate) trait RoutineAccessReceipts: Send + Sync + 'static {
    fn scheduled_action_receipt<T: RequiredPermission>(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> impl Future<Output = std::result::Result<EntityAccessReceipt<T>, AccessError>> + Send;
}

impl<A: EntityAccessService> RoutineAccessReceipts for A {
    fn scheduled_action_receipt<T: RequiredPermission>(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> impl Future<Output = std::result::Result<EntityAccessReceipt<T>, AccessError>> + Send {
        let id = id.to_string();
        async move {
            EntityAccessService::generate_entity_access_receipt::<T>(
                self,
                user,
                None,
                &id,
                EntityType::ScheduledAction,
            )
            .await
        }
    }
}

/// In-process [`RoutineService`] backed directly by the harness's
/// [`ScheduledActionService`] and [`EntityAccessService`].
pub struct InProcessRoutineService<S, A> {
    service: Arc<S>,
    access: Arc<A>,
    timeout: Duration,
}

impl<S, A> Clone for InProcessRoutineService<S, A> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            access: Arc::clone(&self.access),
            timeout: self.timeout,
        }
    }
}

impl<S, A> InProcessRoutineService<S, A>
where
    S: ScheduledActionService,
    A: RoutineAccessReceipts,
{
    pub fn new(service: Arc<S>, access: Arc<A>) -> Self {
        Self {
            service,
            access,
            timeout: REQUEST_TIMEOUT,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    async fn timed<T>(&self, fut: impl Future<Output = Result<T>>) -> Result<T> {
        tokio::time::timeout(self.timeout, fut)
            .await
            .unwrap_or_else(|_| Err(request_timed_out()))
    }

    async fn run_span<T>(
        &self,
        operation: &'static str,
        fut: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        // Keep span attributes strictly content-free: no user email, routine
        // name, instructions, task payload, or error text.
        let span = tracing::info_span!("routine", operation);
        fut.instrument(span).await
    }

    async fn run<T>(
        &self,
        operation: &'static str,
        fut: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        self.run_span(operation, self.timed(fut)).await
    }

    async fn create_inner(
        &self,
        user: &MacroUserIdStr<'static>,
        config: &RoutineConfiguration,
    ) -> Result<RoutineInfo> {
        let mut body = configuration_body(config, Utc::now(), None)?;
        body["enabled"] = true.into();
        ensure_request_within_limit(&body)?;
        let input: ActionConfiguration =
            serde_json::from_value(body).map_err(|error| invalid_routine(&error.to_string()))?;

        // Match `RoutineClient` + `axum_router::create_action`: internal
        // acting-user requests always create as `CreationPrincipal::User` with
        // `Requester::Program` and no ambient routine/correlation context.
        let principal = CreationPrincipal::User(user.clone());
        let caller = RunCaller {
            routine: None,
            correlation: None,
            requester: Requester::Program,
        };
        let saved = self
            .service
            .create_action_from(&principal, input, caller, None)
            .await
            .map_err(map_service_error)?;
        bounded_action_to_info(saved.into_action())
    }

    async fn list_inner(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<RoutineInfo>> {
        let actions = self
            .service
            .get_actions(user.clone(), true, ListScope::TopLevel)
            .await
            .map_err(map_service_error)?;
        let responses: Vec<ScheduledActionResponse> = actions
            .into_iter()
            .map(ScheduledActionResponse::from)
            .collect();
        ensure_response_within_limit(&responses)?;
        responses
            .into_iter()
            .rev()
            .map(|response| action_to_info(response.action))
            .collect()
    }

    async fn read_inner(&self, user: &MacroUserIdStr<'static>, id: Uuid) -> Result<RoutineDetails> {
        // Each phase mirrors one HTTP request in `RoutineClient::read`, so each
        // gets its own 30-second deadline.
        let (receipt, routine) = self
            .timed(async {
                let receipt = self
                    .access
                    .scheduled_action_receipt::<ViewAccessLevel>(user, id)
                    .await
                    .map_err(map_access_error)?;
                let action = self
                    .service
                    .get_action(&receipt)
                    .await
                    .map_err(map_service_error)?;
                let routine = bounded_action_to_info(action)?;
                Ok((receipt, routine))
            })
            .await?;
        let runs = self
            .timed(async {
                let records = self
                    .service
                    .get_execution_records(receipt)
                    .await
                    .map_err(map_service_error)?;
                let responses: Vec<ExecutionRecordResponse> = records
                    .into_iter()
                    .map(ExecutionRecordResponse::from)
                    .collect();
                ensure_response_within_limit(&responses)?;
                responses
                    .into_iter()
                    .take(MAX_HISTORY_RUNS)
                    .map(|record| {
                        serde_json::to_value(record).context("Invalid routine service response")
                    })
                    .collect::<Result<Vec<Value>>>()
            })
            .await?;
        Ok(RoutineDetails { routine, runs })
    }

    async fn update_inner(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        config: &RoutineConfiguration,
    ) -> Result<RoutineInfo> {
        // Phase 1 mirrors `GET /scheduled-actions/{id}` under its own 30-second
        // budget: a replacement is built against what is saved so we do not
        // drop fields routine tools cannot state, and keep saved apps/flags.
        let saved = self
            .timed(async {
                let view_receipt = self
                    .access
                    .scheduled_action_receipt::<ViewAccessLevel>(user, id)
                    .await
                    .map_err(map_access_error)?;
                let saved = self
                    .service
                    .get_action(&view_receipt)
                    .await
                    .map_err(map_service_error)?;
                let saved_response = ScheduledActionResponse::from(saved);
                ensure_response_within_limit(&saved_response)?;
                Ok(saved_response.action)
            })
            .await?;
        let _ = saved
            .id
            .ok_or_else(|| anyhow::anyhow!("Invalid routine service response"))?;
        let saved_trigger =
            serde_json::to_value(&saved.trigger).context("Invalid routine service response")?;
        RoutineConfiguration::from_saved(&saved.name, &saved_trigger, &saved.task)?;

        // Phase 2 mirrors `PUT /scheduled-actions/{id}` under its own 30-second
        // budget: client-side validation runs before the PUT, and the server's
        // `EditAccessLevel` extractor runs before body-limit and JSON parsing.
        let body = configuration_body(config, Utc::now(), Some(&saved.task))?;
        self.timed(async {
            let edit_receipt = self
                .access
                .scheduled_action_receipt::<EditAccessLevel>(user, id)
                .await
                .map_err(map_access_error)?;
            ensure_request_within_limit(&body)?;
            let input: ActionConfigurationUpdate = serde_json::from_value(body)
                .map_err(|error| invalid_routine(&error.to_string()))?;

            let updated = self
                .service
                .update_action(edit_receipt, input, Requester::Program)
                .await
                .map_err(map_service_error)?;
            bounded_action_to_info(updated)
        })
        .await
    }

    async fn set_enabled_inner(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        enabled: bool,
    ) -> Result<RoutineInfo> {
        let receipt = self
            .access
            .scheduled_action_receipt::<EditAccessLevel>(user, id)
            .await
            .map_err(map_access_error)?;
        let action = self
            .service
            .set_enabled(receipt, enabled, Requester::Program)
            .await
            .map_err(map_service_error)?;
        bounded_action_to_info(action)
    }

    async fn delete_inner(&self, user: &MacroUserIdStr<'static>, id: Uuid) -> Result<()> {
        let receipt = self
            .access
            .scheduled_action_receipt::<OwnerAccessLevel>(user, id)
            .await
            .map_err(map_access_error)?;
        self.service
            .delete_action(receipt)
            .await
            .map_err(map_service_error)
    }

    async fn run_now_inner(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> Result<RoutineRunStarted> {
        let receipt = self
            .access
            .scheduled_action_receipt::<OwnerAccessLevel>(user, id)
            .await
            .map_err(map_access_error)?;
        let execution = self
            .service
            .execute_action_now(receipt)
            .await
            .map_err(map_service_error)?;
        ensure_response_within_limit(&execution)?;
        let resource = execution
            .resource
            .map(serde_json::to_value)
            .transpose()
            .context("Invalid routine service response")?;
        Ok(RoutineRunStarted {
            routine_id: execution.action_id,
            resource,
        })
    }
}

#[async_trait]
impl<S, A> RoutineService for InProcessRoutineService<S, A>
where
    S: ScheduledActionService,
    A: RoutineAccessReceipts,
{
    async fn create(
        &self,
        user: &MacroUserIdStr<'static>,
        config: &RoutineConfiguration,
    ) -> Result<RoutineInfo> {
        self.run("create", self.create_inner(user, config)).await
    }

    async fn list(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<RoutineInfo>> {
        self.run("list", self.list_inner(user)).await
    }

    async fn read(&self, user: &MacroUserIdStr<'static>, id: Uuid) -> Result<RoutineDetails> {
        self.run_span("read", self.read_inner(user, id)).await
    }

    async fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        config: &RoutineConfiguration,
    ) -> Result<RoutineInfo> {
        self.run_span("update", self.update_inner(user, id, config))
            .await
    }

    async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        enabled: bool,
    ) -> Result<RoutineInfo> {
        self.run("set_enabled", self.set_enabled_inner(user, id, enabled))
            .await
    }

    async fn delete(&self, user: &MacroUserIdStr<'static>, id: Uuid) -> Result<()> {
        self.run("delete", self.delete_inner(user, id)).await
    }

    async fn run_now(&self, user: &MacroUserIdStr<'static>, id: Uuid) -> Result<RoutineRunStarted> {
        self.run("run_now", self.run_now_inner(user, id)).await
    }
}

/// Startup-only cell so tool contexts constructed early in `run()` (`cognition`,
/// `public_mcp`, `RigTurnEngine`, `reviews`) share the harness's in-process
/// [`RoutineService`] once [`super::build`] constructs `SchedulingRuntime`.
///
/// Bound before any HTTP listener, egress server, trigger, or scheduler worker
/// begins serving. Calls arriving before binding fail closed without panicking.
#[derive(Clone, Default)]
pub struct LateBoundRoutineToolContext {
    inner: Arc<OnceLock<Arc<dyn RoutineService>>>,
}

impl LateBoundRoutineToolContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tool_context(&self) -> RoutineToolContext {
        RoutineToolContext {
            service: Some(Arc::new(LateBoundRoutineService(Arc::clone(&self.inner)))),
        }
    }

    pub fn bind(&self, service: Arc<dyn RoutineService>) -> std::result::Result<(), &'static str> {
        self.inner
            .set(service)
            .map_err(|_| "routine tool context was initialized twice")
    }
}

struct LateBoundRoutineService(Arc<OnceLock<Arc<dyn RoutineService>>>);

impl LateBoundRoutineService {
    fn service(&self) -> Result<&dyn RoutineService> {
        self.0.get().map(Arc::as_ref).ok_or_else(|| {
            tracing::error!("routine service invoked before initialization");
            service_unavailable()
        })
    }
}

#[async_trait]
impl RoutineService for LateBoundRoutineService {
    async fn create(
        &self,
        user: &MacroUserIdStr<'static>,
        config: &RoutineConfiguration,
    ) -> Result<RoutineInfo> {
        self.service()?.create(user, config).await
    }

    async fn list(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<RoutineInfo>> {
        self.service()?.list(user).await
    }

    async fn read(&self, user: &MacroUserIdStr<'static>, id: Uuid) -> Result<RoutineDetails> {
        self.service()?.read(user, id).await
    }

    async fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        config: &RoutineConfiguration,
    ) -> Result<RoutineInfo> {
        self.service()?.update(user, id, config).await
    }

    async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        enabled: bool,
    ) -> Result<RoutineInfo> {
        self.service()?.set_enabled(user, id, enabled).await
    }

    async fn delete(&self, user: &MacroUserIdStr<'static>, id: Uuid) -> Result<()> {
        self.service()?.delete(user, id).await
    }

    async fn run_now(&self, user: &MacroUserIdStr<'static>, id: Uuid) -> Result<RoutineRunStarted> {
        self.service()?.run_now(user, id).await
    }
}

fn configuration_body(
    config: &RoutineConfiguration,
    now: DateTime<Utc>,
    saved_task: Option<&Value>,
) -> Result<Value> {
    config.validate(now)?;
    Ok(serde_json::json!({
        "name": config.name,
        "kind": "Agent",
        "trigger": config.trigger(now)?,
        "task": config.task(saved_task),
    }))
}

fn bounded_action_to_info(action: ScheduledAction) -> Result<RoutineInfo> {
    let response = ScheduledActionResponse::from(action);
    ensure_response_within_limit(&response)?;
    action_to_info(response.action)
}

fn action_to_info(action: ScheduledAction) -> Result<RoutineInfo> {
    let id = action
        .id
        .ok_or_else(|| anyhow::anyhow!("Invalid routine service response"))?;
    let trigger =
        serde_json::to_value(&action.trigger).context("Invalid routine service response")?;
    let configuration = RoutineConfiguration::from_saved(&action.name, &trigger, &action.task);
    Ok(RoutineInfo {
        id,
        name: action.name,
        enabled: action.enabled,
        not_editable_here: configuration.as_ref().err().map(ToString::to_string),
        configuration: configuration.ok(),
        next_run_at: action.next_run_at,
    })
}

fn reason_text(body: &[u8]) -> String {
    let reason = String::from_utf8_lossy(&body[..body.len().min(MAX_REASON_BYTES)]);
    let reason = reason.trim();
    if reason.is_empty() {
        "no reason given".to_owned()
    } else {
        reason.to_owned()
    }
}

fn request_timed_out() -> anyhow::Error {
    anyhow::anyhow!(
        "Routine request failed. Check ListRoutines before retrying a creation; the write may have succeeded."
    )
}

fn invalid_routine(reason: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "Invalid routine ({}). Check the triggers and steps; select agents from ListAgents using their bot.botId.",
        reason_text(reason.as_bytes())
    )
}

fn unavailable_to_user(reason: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "Routine or target is unavailable to this user ({}).",
        reason_text(reason.as_bytes())
    )
}

fn conflict() -> anyhow::Error {
    anyhow::anyhow!("Routine is running or changed. Read it again before editing.")
}

fn allowance_exhausted() -> anyhow::Error {
    anyhow::anyhow!("The user's AI allowance is exhausted, so the routine cannot run now.")
}

fn routine_limit_reached(error: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "Routine not saved as active: {error} Tell the user. They can pause or delete routines they no longer need, or upgrade their plan. Do not pause or delete routines to make room unless they ask."
    )
}

fn apps_not_connected(error: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "Routine not run: {error} Ask the user to connect the apps it names (DiscoverConnectors gives a link)."
    )
}

fn apps_unsupported(error: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "Routine not run: {error} Ask the user whether to remove those apps from requiredApps or select an agent that can use apps."
    )
}

fn unprocessable_save(reason: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "Invalid routine configuration, or a required app is not connected or unusable by the selected agent ({}). Ask the user to connect each app in requiredApps (DiscoverConnectors gives a link) or remove it.",
        reason_text(reason.as_bytes())
    )
}

fn service_unavailable() -> anyhow::Error {
    anyhow::anyhow!(
        "Routine service is unavailable. Check ListRoutines before retrying a creation."
    )
}

fn map_access_error(error: AccessError) -> anyhow::Error {
    match error {
        AccessError::Unauthorized => {
            unavailable_to_user("User does not have access to the requested resource")
        }
        AccessError::UnauthorizedWithMessage(message) => unavailable_to_user(message),
        AccessError::NotFound(message) => unavailable_to_user(&format!("Not found: {message}")),
        AccessError::BadRequest(message) => invalid_routine(&format!("Bad request: {message}")),
        AccessError::Unavailable(_) | AccessError::Internal(_) => {
            tracing::error!(error = ?error, "routine entity access check failed");
            service_unavailable()
        }
    }
}

fn map_admission_error(admission: AiAdmissionError) -> anyhow::Error {
    match admission {
        AiAdmissionError::Denied(_) => allowance_exhausted(),
        AiAdmissionError::Unavailable => service_unavailable(),
    }
}

/// Mirror `ScheduledActionApiError::into_response` + `RoutineClient::request_bytes`
/// exhaustively so new domain error variants fail to compile until mapped.
fn map_service_error(error: anyhow::Error) -> anyhow::Error {
    if let Some(admission) = error.downcast_ref::<AiAdmissionError>() {
        return map_admission_error(*admission);
    }
    if let Some(policy) = error.downcast_ref::<ActionPolicyError>() {
        return match policy {
            ActionPolicyError::RoutineLimitReached(_) => routine_limit_reached(&policy.to_string()),
            ActionPolicyError::NotFound
            | ActionPolicyError::NotSuggesting
            | ActionPolicyError::OwnerIdentityNeedsPerson
            | ActionPolicyError::OwnerIdentityNeedsAccountHolder => {
                unavailable_to_user(&policy.for_caller())
            }
            ActionPolicyError::UpdateConflict
            | ActionPolicyError::TooManySubRoutines
            | ActionPolicyError::UnreviewedRewrite => conflict(),
            ActionPolicyError::NoFutureFirings
            | ActionPolicyError::EventManagementDisabled
            | ActionPolicyError::EmailLabelsDisabled
            | ActionPolicyError::TaskDatesDisabled
            | ActionPolicyError::SubRoutinesDisabled
            | ActionPolicyError::ConditionsDisabled
            | ActionPolicyError::InvalidAppearance(_)
            | ActionPolicyError::GithubNotLinked
            | ActionPolicyError::UnknownInboxes
            | ActionPolicyError::DescriptionTooLong
            | ActionPolicyError::KeyOutsideRun
            | ActionPolicyError::SpawnOutsideRun
            | ActionPolicyError::Spawn(_)
            | ActionPolicyError::InvalidSubRoutine { .. }
            | ActionPolicyError::InvalidKey
            | ActionPolicyError::NotSubRoutine
            | ActionPolicyError::NulCharacter(_) => invalid_routine(&policy.for_caller()),
        };
    }
    if let Some(usage) = error.downcast_ref::<UsageRequestError>() {
        return invalid_routine(&usage.to_string());
    }
    if let Some(draft) = error.downcast_ref::<InvalidDraft>() {
        return invalid_routine(&draft.to_string());
    }
    if let Some(job) = error.downcast_ref::<DraftJobError>() {
        return match job {
            DraftJobError::NotFound => unavailable_to_user(&job.to_string()),
            DraftJobError::TooMany => conflict(),
        };
    }
    if let Some(code) = error.downcast_ref::<CodeCheckError>() {
        return match code {
            CodeCheckError::DoesNotCheck { .. } => invalid_routine(&code.to_string()),
            CodeCheckError::Unavailable(_) => service_unavailable(),
        };
    }
    if let Some(input) = error.downcast_ref::<TemplateInputError>() {
        return invalid_routine(&input.to_string());
    }
    if let Some(validation) = error.downcast_ref::<TargetValidationError>() {
        return match validation {
            TargetValidationError::InvalidTask
            | TargetValidationError::InvalidProgram(_)
            | TargetValidationError::SessionsUnavailable
            | TargetValidationError::UnusableItems(_)
            | TargetValidationError::ItemsUnavailable => invalid_routine(&validation.to_string()),
            TargetValidationError::ExplicitAgentRequired
            | TargetValidationError::ExplicitAppsRequired
            | TargetValidationError::ExplicitStepsRequired
            | TargetValidationError::ExplicitSubRoutinesRequired => conflict(),
        };
    }
    if let Some(refusal) = error.downcast_ref::<RoutineAppsError>() {
        return match refusal {
            RoutineAppsError::NotConnected(_) => apps_not_connected(&refusal.to_string()),
            RoutineAppsError::Unsupported(_) => apps_unsupported(&refusal.to_string()),
        };
    }
    if let Some(session) = error.downcast_ref::<RoutineSessionError>() {
        return match session {
            RoutineSessionError::Admission(admission) => map_admission_error(*admission),
            RoutineSessionError::InvalidCommand | RoutineSessionError::ModelMismatch => {
                invalid_routine(&session.to_string())
            }
            RoutineSessionError::PersonaUnavailable | RoutineSessionError::Forbidden => {
                unavailable_to_user(&session.to_string())
            }
            RoutineSessionError::AppNotConnected | RoutineSessionError::AppsUnsupported => {
                unprocessable_save(&session.to_string())
            }
            RoutineSessionError::Conflict | RoutineSessionError::TeamAgentComputer => conflict(),
            RoutineSessionError::RuntimeUnavailable
            | RoutineSessionError::OperationFailed
            | RoutineSessionError::PromptDeliveryUnknown
            | RoutineSessionError::SessionMismatch => service_unavailable(),
        };
    }
    if let Some(already_running) = error.downcast_ref::<AlreadyRunningError>() {
        tracing::info!(error = %already_running, "scheduled action already running");
        return conflict();
    }
    if let Some(owner_not_user) = error.downcast_ref::<OwnerNotUserError>() {
        tracing::warn!(error = %owner_not_user, "scheduled action owner is not a user");
        return invalid_routine(&owner_not_user.to_string());
    }
    tracing::error!(error = ?error, "scheduled action api error");
    service_unavailable()
}

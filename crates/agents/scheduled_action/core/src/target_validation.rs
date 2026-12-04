//! Configuration acceptance policy. Runtime provisioning belongs to execution only.

use std::sync::Arc;

use agent_session_core::routines::{RoutineSessions, ValidateRoutineSession};
use anyhow::Result;
use macro_user_id::user_id::MacroUserIdStr;
use routine_program::{ProgramError, RoutineProgram};
use serde_json::Value;

use super::{
    knob_entities::{UnusableKnob, unusable_items, unusable_knobs},
    models::ResolvedTaskTarget,
    ports::{KnobEntities, TaskTargetValidator},
};

/// Safe configuration failures, independent of transport status codes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TargetValidationError {
    #[error("invalid routine task; add steps, or select a model or agent and provide instructions")]
    InvalidTask,
    /// The steps break a structural rule; the message says which.
    #[error("{0}")]
    InvalidProgram(#[from] ProgramError),
    /// The scheduler has no session domain to authorize agents or apps with.
    #[error("this scheduler cannot check agents or required apps")]
    SessionsUnavailable,
    #[error("this routine selects an agent; reload or upgrade your client before updating")]
    ExplicitAgentRequired,
    #[error("this routine requires apps; reload or upgrade your client before updating")]
    ExplicitAppsRequired,
    #[error("this routine has steps; reload or upgrade your client before updating")]
    ExplicitStepsRequired,
    #[error("this routine defines sub-routines; reload or upgrade your client before updating")]
    ExplicitSubRoutinesRequired,
    /// Entity knobs naming items the owner can't use, one problem each.
    #[error("{}", .0.join("; "))]
    UnusableItems(Vec<String>),
    /// The scheduler has no way to look up the items entity knobs name.
    #[error("this scheduler cannot check the items routines use")]
    ItemsUnavailable,
}

/// Default acceptance policy for composition roots without a session domain.
pub struct ModelOnlyTargets;

impl TaskTargetValidator for ModelOnlyTargets {
    async fn validate_task(&self, task: &Value, _owner: &MacroUserIdStr<'static>) -> Result<()> {
        let program = parse_program(task)?;
        for program in with_sub_routines(&program) {
            // Agents and required apps need the session domain to authorize them.
            let agent = program.agent_steps().into_iter().any(|step| {
                matches!(
                    ResolvedTaskTarget::of(step),
                    Ok(ResolvedTaskTarget::Agent { .. })
                )
            });
            if agent || !program.mcp_servers.is_empty() {
                return Err(TargetValidationError::SessionsUnavailable.into());
            }
            let items = program
                .code_steps()
                .iter()
                .any(|step| step.entities().next().is_some());
            if items {
                return Err(TargetValidationError::ItemsUnavailable.into());
            }
        }
        Ok(())
    }

    /// Routines with entity knobs can't be saved here, so none has any.
    async fn unusable_knobs(
        &self,
        task: &Value,
        _owner: &MacroUserIdStr<'static>,
    ) -> Result<Vec<UnusableKnob>> {
        let Ok(program) = RoutineProgram::from_task(task) else {
            return Ok(Vec::new());
        };
        if program
            .code_steps()
            .iter()
            .any(|step| step.entities().next().is_some())
        {
            return Err(TargetValidationError::ItemsUnavailable.into());
        }
        Ok(Vec::new())
    }
}

/// Authorizes every agent step's selection without opening a session or
/// checking runtime connectivity, so a self-hosted agent can be saved while
/// its runtime is offline, and checks the owner can use every item the
/// program's entity knobs name.
pub struct TargetValidation<Sessions> {
    sessions: Arc<Sessions>,
    entities: Option<Arc<dyn KnobEntities>>,
}

impl<Sessions> TargetValidation<Sessions> {
    /// Entity knobs are refused until [`Self::with_knob_entities`] says how
    /// to look their items up.
    pub fn new(sessions: Arc<Sessions>) -> Self {
        Self {
            sessions,
            entities: None,
        }
    }

    pub fn with_knob_entities(mut self, entities: Arc<dyn KnobEntities>) -> Self {
        self.entities = Some(entities);
        self
    }
}

impl<Sessions: RoutineSessions> TaskTargetValidator for TargetValidation<Sessions> {
    async fn validate_task(&self, task: &Value, owner: &MacroUserIdStr<'static>) -> Result<()> {
        let program = parse_program(task)?;
        // A sub-routine's agents, apps and items are checked now, as a
        // routine's are, so a spawn doesn't fail on them later.
        let mut unusable = self.validate_program(&program, owner).await?;
        for definition in &program.sub_routines {
            let problems = self.validate_program(&definition.program(), owner).await?;
            unusable.extend(
                problems
                    .into_iter()
                    .map(|problem| format!("sub-routine `{}`: {problem}", definition.id)),
            );
        }
        if !unusable.is_empty() {
            return Err(TargetValidationError::UnusableItems(unusable).into());
        }
        Ok(())
    }

    async fn unusable_knobs(
        &self,
        task: &Value,
        owner: &MacroUserIdStr<'static>,
    ) -> Result<Vec<UnusableKnob>> {
        self.unusable_knobs_of(task, owner).await
    }
}

impl<Sessions: RoutineSessions> TargetValidation<Sessions> {
    /// Authorizes one program's agents and apps, and lists the problems with
    /// the items its entity knobs name.
    async fn validate_program(
        &self,
        program: &RoutineProgram,
        owner: &MacroUserIdStr<'static>,
    ) -> Result<Vec<String>> {
        for step in program.agent_steps() {
            let (bot_id, model) = ResolvedTaskTarget::of(step)?.session_target();
            self.sessions
                .validate(ValidateRoutineSession {
                    owner: owner.clone(),
                    bot_id,
                    model: model.map(str::to_owned),
                    mcp_servers: program.mcp_servers.clone(),
                })
                .await?;
        }
        let steps = program.code_steps();
        if !steps.iter().any(|step| step.entities().next().is_some()) {
            return Ok(Vec::new());
        }
        let Some(entities) = &self.entities else {
            return Err(TargetValidationError::ItemsUnavailable.into());
        };
        let unusable = unusable_items(entities.as_ref(), owner, &steps)
            .await
            .map_err(|error| anyhow::anyhow!("could not check a routine's items: {error}"))?;
        Ok(unusable.iter().map(|item| item.save_problem()).collect())
    }

    async fn unusable_knobs_of(
        &self,
        task: &Value,
        owner: &MacroUserIdStr<'static>,
    ) -> Result<Vec<UnusableKnob>> {
        // A stored task that no longer parses has no knobs to show.
        let Ok(program) = RoutineProgram::from_task(task) else {
            return Ok(Vec::new());
        };
        if !program
            .code_steps()
            .iter()
            .any(|step| step.entities().next().is_some())
        {
            return Ok(Vec::new());
        }
        let Some(entities) = &self.entities else {
            return Err(TargetValidationError::ItemsUnavailable.into());
        };
        unusable_knobs(entities.as_ref(), owner, &program)
            .await
            .map_err(|error| anyhow::anyhow!("could not check a routine's items: {error}"))
    }
}

/// A stored task's program, checked structurally, each agent step with a
/// target, its sub-routines' too.
pub(super) fn parse_program(task: &Value) -> Result<RoutineProgram, TargetValidationError> {
    let program =
        RoutineProgram::from_task(task).map_err(|_| TargetValidationError::InvalidTask)?;
    program.validate()?;
    for program in with_sub_routines(&program) {
        for step in program.agent_steps() {
            ResolvedTaskTarget::of(step).map_err(|_| TargetValidationError::InvalidTask)?;
        }
    }
    Ok(program)
}

/// `program`, then each of its sub-routines as a program of its own.
fn with_sub_routines(program: &RoutineProgram) -> Vec<RoutineProgram> {
    std::iter::once(program.clone())
        .chain(
            program
                .sub_routines
                .iter()
                .map(routine_program::SubRoutineDefinition::program),
        )
        .collect()
}

/// The raw JSON preserves absent versus explicit null without changing stored contracts.
/// Even a malformed historical selection must not be silently erased by an old client.
pub(super) fn require_explicit_selection(previous: &Value, incoming: &Value) -> Result<()> {
    if previous.get("agent").is_some_and(|agent| !agent.is_null())
        && incoming.get("agent").is_none()
        && incoming.get("steps").is_none()
    {
        return Err(TargetValidationError::ExplicitAgentRequired.into());
    }
    // Same for required apps: a client that predates them omits the key, and
    // an update must not drop the apps it never showed.
    if previous
        .get("mcp_servers")
        .and_then(Value::as_array)
        .is_some_and(|servers| !servers.is_empty())
        && incoming.get("mcp_servers").is_none()
    {
        return Err(TargetValidationError::ExplicitAppsRequired.into());
    }
    // A client that predates steps, or a tab loaded before they were added,
    // sends a single agent task; saving it would delete the steps.
    if previous.get("steps").is_some_and(|steps| !steps.is_null())
        && incoming.get("steps").is_none()
    {
        return Err(TargetValidationError::ExplicitStepsRequired.into());
    }
    // A client that predates sub-routines would delete a routine's
    // definitions.
    if non_empty(previous, "sub_routines") && incoming.get("sub_routines").is_none() {
        return Err(TargetValidationError::ExplicitSubRoutinesRequired.into());
    }
    Ok(())
}

#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod test;
/// `incoming` with the inputs a spawned routine was started with, when an
/// edit leaves them out. They are values its parent's run gave, which no
/// editor shows, so an edit keeps them unless it states its own; `[]` clears
/// them, and is then left out, as a task without inputs is stored.
pub(super) fn keep_inputs(previous: &Value, mut incoming: Value) -> Value {
    let Some(fields) = incoming.as_object_mut() else {
        return incoming;
    };
    if non_empty(previous, "inputs")
        && fields.contains_key("steps")
        && let Some(inputs) = previous.get("inputs")
    {
        fields.entry("inputs").or_insert_with(|| inputs.clone());
    }
    if fields
        .get("inputs")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty)
    {
        fields.remove("inputs");
    }
    incoming
}

fn non_empty(task: &Value, key: &str) -> bool {
    task.get(key)
        .and_then(Value::as_array)
        .is_some_and(|items| !items.is_empty())
}


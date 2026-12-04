//! Sub-routines a routine defines: routines its runs create, kept on the
//! parent's program so its owner reads and edits them, and their code is
//! checked when the parent is saved. A step creates one with
//! `subRoutines.<id>.spawn({ inputs, at, key })`, passing the values that
//! change per spawn as typed inputs.

use std::fmt;

use bots::domain::models::AgentMcpServer;
use model_entity::EntityAppearance;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    knob::KnobName,
    model::{RoutineProgram, Step},
};

#[cfg(test)]
mod test;

/// A routine this routine's runs create. Defined on the parent, so its
/// owner can read and change its steps and knobs, and its code is
/// type-checked with the parent's; each one a run spawns is a sub-routine
/// running a copy of these steps, with the inputs the spawning step gave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = RoutineSubRoutine))]
#[serde(deny_unknown_fields)]
pub struct SubRoutineDefinition {
    /// How code names it: `subRoutines.<id>.spawn(...)`, e.g.
    /// `check_replies`.
    pub id: SubRoutineId,
    /// The name each routine spawned from it gets, unless the spawn names
    /// it, e.g. "Check for thread replies".
    pub name: String,
    /// What it is for, for the owner.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Its icon and colour, given to each routine spawned from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schema(nullable = false))]
    pub appearance: Option<EntityAppearance>,
    /// When a routine spawned from it runs.
    pub trigger: SubRoutineTrigger,
    /// The values the spawning step passes, which its code reads as
    /// `inputs.<name>` and its Ask AI step is told. Unlike knobs, which its
    /// owner sets once, they change with every spawn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<RoutineInput>,
    /// Its steps, run in order, as a routine's.
    pub steps: Vec<Step>,
    /// Apps its Ask AI step requires, as a routine's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp_servers: Vec<AgentMcpServer>,
}

/// When a routine spawned from a definition runs. The spawning step may
/// give any routine trigger instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = RoutineSubRoutineTrigger))]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SubRoutineTrigger {
    /// Once: at the time the spawning step gives (`at`), else
    /// `after_minutes` after it is spawned, else as soon as it is spawned.
    Once {
        /// Minutes after the spawn it runs when the step gives no time.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after_minutes: Option<u32>,
    },
    /// On a cron schedule (6 fields, from seconds), from when it is spawned
    /// until it is switched off or deleted.
    Cron {
        /// The schedule, e.g. `0 0 9 * * MON-FRI`.
        schedule: String,
        /// The IANA time zone it is read in.
        timezone: String,
    },
}

/// A value a spawned routine receives from the step that spawned it, read
/// as `inputs.<name>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = RoutineInput))]
#[serde(deny_unknown_fields)]
pub struct RoutineInput {
    /// How code reads it: `inputs.<name>`, camelCase.
    pub name: KnobName,
    /// What kind of value it is.
    #[serde(rename = "type")]
    pub kind: InputKind,
    /// What it is, for the owner and the Ask AI step.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// On a definition, the value used when the spawning step gives none;
    /// without one the step must give it. On a spawned routine, the value it
    /// was spawned with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
}

/// The kinds of value an input holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = RoutineInputKind))]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    /// A string, such as an id or a subject.
    Text,
    /// A number.
    Number,
    /// True or false.
    Boolean,
    /// A list of strings, such as ids.
    TextList,
    /// Any JSON but `null`.
    Json,
}

impl InputKind {
    /// The TypeScript type code reads it as.
    pub(crate) fn ts_type(self) -> &'static str {
        match self {
            Self::Text => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::TextList => "string[]",
            Self::Json => "any",
        }
    }

    /// Whether `value` is one of these.
    pub(crate) fn fits(self, value: &Value) -> bool {
        match self {
            Self::Text => value.is_string(),
            Self::Number => value.is_number(),
            Self::Boolean => value.is_boolean(),
            Self::TextList => value
                .as_array()
                .is_some_and(|items| items.iter().all(Value::is_string)),
            // A stored `null` reads back as no value at all, so it is never
            // one: an input left out takes its default instead.
            Self::Json => !value.is_null(),
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "a number",
            Self::Boolean => "true or false",
            Self::TextList => "a list of text",
            Self::Json => "JSON other than null",
        }
    }
}

impl RoutineInput {
    /// Why `value` can't be this input's, if it can't.
    pub(crate) fn misfit(&self, value: &Value) -> Option<String> {
        if !self.kind.fits(value) {
            return Some(format!("must be {}", self.kind.describe()));
        }
        let bytes = value.to_string().len();
        (bytes > crate::limits::MAX_INPUT_BYTES).then(|| {
            format!(
                "can be at most {} KB as JSON",
                crate::limits::MAX_INPUT_BYTES / 1024
            )
        })
    }
}

/// Names a sub-routine for code: a lowercase letter, then up to 31
/// lowercase letters, digits or underscores.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(try_from = "String", into = "String")]
pub struct SubRoutineId(String);

impl SubRoutineId {
    /// The id as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SubRoutineId {
    type Error = InvalidSubRoutineId;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if crate::model::is_identifier(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidSubRoutineId(value))
        }
    }
}

impl From<SubRoutineId> for String {
    fn from(id: SubRoutineId) -> Self {
        id.0
    }
}

impl fmt::Display for SubRoutineId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A sub-routine id that is not a lowercase identifier.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "sub-routine id `{0}` must be a lowercase letter followed by up to 31 lowercase letters, digits or underscores"
)]
pub struct InvalidSubRoutineId(String);

/// Why a definition can't be spawned with the inputs given. Messages are
/// for the code that spawned it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpawnError {
    /// The routine defines no sub-routine by that id.
    #[error("this routine defines no sub-routine `{wanted}`; it defines: {defined}")]
    Unknown {
        /// The id asked for.
        wanted: String,
        /// The ids it defines, comma separated, or "none".
        defined: String,
    },
    /// An input the definition doesn't declare.
    #[error("sub-routine `{sub_routine}` has no input `{input}`")]
    UnknownInput {
        /// The definition.
        sub_routine: SubRoutineId,
        /// The input given.
        input: String,
    },
    /// An input without a default that the spawn didn't give.
    #[error("sub-routine `{sub_routine}` needs input `{input}`")]
    MissingInput {
        /// The definition.
        sub_routine: SubRoutineId,
        /// The input missing.
        input: KnobName,
    },
    /// An input whose value doesn't fit its kind.
    #[error("sub-routine `{sub_routine}` input `{input}` {reason}")]
    InputValue {
        /// The definition.
        sub_routine: SubRoutineId,
        /// The input.
        input: KnobName,
        /// What is wrong.
        reason: String,
    },
}

impl SubRoutineDefinition {
    /// Its steps and apps as a program of their own, without inputs: what
    /// its step rules are checked on.
    pub fn program(&self) -> RoutineProgram {
        let mut program = RoutineProgram::new(self.steps.clone());
        program.mcp_servers = self.mcp_servers.clone();
        program
    }

    /// The program a routine spawned from it runs: its steps, with every
    /// input holding the value `given` names or its default.
    pub fn spawn(&self, given: &Map<String, Value>) -> Result<RoutineProgram, SpawnError> {
        if let Some(unknown) = given
            .keys()
            .find(|name| !self.inputs.iter().any(|input| input.name.as_str() == *name))
        {
            return Err(SpawnError::UnknownInput {
                sub_routine: self.id.clone(),
                input: unknown.clone(),
            });
        }
        let mut inputs = Vec::with_capacity(self.inputs.len());
        for input in &self.inputs {
            let value = given
                .get(input.name.as_str())
                .or(input.value.as_ref())
                .cloned()
                .ok_or_else(|| SpawnError::MissingInput {
                    sub_routine: self.id.clone(),
                    input: input.name.clone(),
                })?;
            if let Some(reason) = input.misfit(&value) {
                return Err(SpawnError::InputValue {
                    sub_routine: self.id.clone(),
                    input: input.name.clone(),
                    reason,
                });
            }
            inputs.push(RoutineInput {
                value: Some(value),
                ..input.clone()
            });
        }
        let mut program = self.program();
        program.inputs = inputs;
        Ok(program)
    }
}

impl RoutineProgram {
    /// The sub-routine it defines under `id`, or why there is none.
    pub fn sub_routine(&self, id: &str) -> Result<&SubRoutineDefinition, SpawnError> {
        self.sub_routines
            .iter()
            .find(|definition| definition.id.as_str() == id)
            .ok_or_else(|| SpawnError::Unknown {
                wanted: id.to_owned(),
                defined: if self.sub_routines.is_empty() {
                    "none".to_owned()
                } else {
                    self.sub_routines
                        .iter()
                        .map(|definition| format!("`{}`", definition.id))
                        .collect::<Vec<_>>()
                        .join(", ")
                },
            })
    }

    /// Its inputs' values by name: `main`'s `inputs`. Empty unless another
    /// routine's step spawned it.
    pub fn input_values(&self) -> Map<String, Value> {
        self.inputs
            .iter()
            .filter_map(|input| Some((input.name.as_str().to_owned(), input.value.clone()?)))
            .collect()
    }

    /// Whether it or any sub-routine it defines has a code step.
    pub fn has_code(&self) -> bool {
        !self.code_steps().is_empty()
            || self.sub_routines.iter().any(|definition| {
                definition
                    .steps
                    .iter()
                    .any(|step| matches!(step, Step::Code(_)))
            })
    }
}

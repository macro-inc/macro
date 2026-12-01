//! The contract between a routine and its code steps: what `main` receives,
//! how each step's `steps` is typed from the steps that run before it, and
//! the version recorded with checked code.

use std::{collections::HashSet, sync::LazyLock};

use sha2::{Digest, Sha256};

use crate::{
    model::{CodeStep, RoutineProgram, SdkFingerprint, Step, StepId},
    sub_routine::{RoutineInput, SubRoutineDefinition, SubRoutineId},
};

#[cfg(test)]
mod test;

/// How to write a code step, for whoever writes one: the agent tool that
/// creates routines, the routine drafter and the Compose Routines skill read
/// the same text.
pub const CODE_STEPS: &str = include_str!("code_steps.md");

/// The ambient declarations code steps are type-checked with: what `main`
/// receives. The SDK's own declarations come from the checker. A step
/// checked with the rest of its routine (see [`RoutineProgram::check_files`])
/// sees `steps` typed with the outputs of the steps before it.
pub const STEP_CONTEXT: &str = r#"import type { Macro } from '@macro-inc/sdk';

declare global {
  /** What a routine code step's `main` receives. */
  interface RoutineStepContext<Steps, Knobs, Inputs = {}, SubRoutines = {}> {
    /** Macro's SDK, acting as the routine's owner. */
    macro: Macro;
    /** This run. */
    run: RoutineRunInfo;
    /** The routine this step belongs to. */
    routine: { id: string; name: string };
    /** What started the run. */
    trigger: RoutineStart;
    /** What the code steps before this one returned, by id. */
    steps: Steps;
    /**
     * This step's knobs by name: values its owner can change without new
     * code, such as a label, a priority or a question for AI.
     */
    knobs: Knobs;
    /**
     * The values the step that spawned this routine gave it, by name. Empty
     * unless another routine's run spawned it from one of its sub-routines.
     */
    inputs: Inputs;
    /**
     * The sub-routines this routine defines, by id:
     * `await subRoutines.check_replies.spawn({ inputs: { threadId }, at, key })`
     * creates one, as this routine's sub-routine, running a copy of its steps
     * with those inputs.
     */
    subRoutines: SubRoutines;
  }

  /** One of a routine's sub-routines, to spawn. */
  interface RoutineSubRoutine<Inputs> {
    /** Create a routine from it, as this routine's sub-routine. */
    spawn(options: RoutineSpawnOptions & Inputs): ReturnType<Macro['routines']['spawn']>;
  }

  /** What spawning a sub-routine takes besides its inputs. */
  type RoutineSpawnOptions = Omit<NonNullable<Parameters<Macro['routines']['spawn']>[1]>, 'inputs'>;

  /** A code step's argument, when it is checked on its own. */
  type StepContext = RoutineStepContext<
    Record<string, unknown>,
    Record<string, unknown>,
    Record<string, unknown>,
    Record<string, RoutineSubRoutine<{ inputs?: Record<string, unknown> }>>
  >;

  interface RoutineRunInfo {
    /** Unique to this run. */
    id: string;
    /**
     * When the run counts as happening (ISO 8601): when its schedule came
     * due, its event happened, or it was started by hand. A dry run that
     * replays a past trigger gets that trigger's time. Use it, never
     * `new Date()`, for "today" or "since".
     */
    at: string;
    /** The IANA time zone to read `at` in: the schedule's, else the owner's. */
    timezone: string;
    /** Whether this is a dry run, whose writes change nothing. */
    dryRun: boolean;
    /** The routine's last finished run before this one. */
    previous: { at: string; outcome: 'succeeded' | 'failed' } | null;
    /** When the routine last ran successfully, for "since the last run" windows. */
    lastSucceededAt: string | null;
  }

  type RoutineStart =
    | { kind: 'schedule'; schedule: string; timezone: string }
    | { kind: 'event'; event: string; item: RoutineItem }
    | { kind: 'manual'; by: string };

  /** The item an event is about, as JSON; its fields depend on the event. */
  type RoutineItem = {
    entity_id: string;
    /** On a message or email event: the id of that message. */
    message_id?: string;
    /** On a channel message event: the message. */
    message: RoutineMessage;
    /**
     * On a reply: the top-level post that started its thread. Missing once
     * that post is deleted; `message.is_reply` still says it is a reply.
     */
    thread_parent?: RoutineMessage;
    [field: string]: any;
  };

  /** A channel message, as a message event carries it. */
  interface RoutineMessage {
    /** Its text, as plain text. */
    text: string;
    /** Who sent it: a person's email, or a bot's or imported author's name. */
    sender: string;
    /** When it was sent (ISO 8601). */
    sent_at: string;
    /** Whether it was edited. */
    edited: boolean;
    /** How many items are attached to it. */
    attachments: number;
    /** Whether it is a reply in a thread, rather than a top-level post. */
    is_reply: boolean;
    /** The id of the top-level post that started its thread: its own id when it is one. */
    root_id: string;
    /**
     * @deprecated The same as `root_id`: set on top-level posts too, so it
     * never tells a reply apart. Use `is_reply`, and `root_id` for the thread.
     */
    thread_id: string;
    /** Set when the message was deleted before the run read it; nothing else is then. */
    unavailable?: string;
  }

  /** What a step's output becomes once stored: JSON. */
  type StepOutput<T> = [T] extends [void]
    ? null
    : T extends string | number | boolean | null
      ? T
      : T extends { toJSON(): infer J }
        ? StepOutput<J>
        : T extends readonly (infer U)[]
          ? StepOutput<U>[]
          : T extends (...args: never[]) => unknown
            ? never
            : T extends object
              ? { [K in keyof T]: StepOutput<T[K]> }
              : unknown;
}
"#;

/// Bytes a step's output may take as JSON.
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;

static CONTRACT: LazyLock<String> = LazyLock::new(|| {
    let digest = Sha256::digest(STEP_CONTEXT.as_bytes());
    digest
        .iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect()
});

/// The version code that checks against `sdk` and today's [`STEP_CONTEXT`]
/// records: a change to either is a new version, which runs check again.
pub fn code_version(sdk: &str) -> SdkFingerprint {
    // Never blank: it always carries the contract's hash.
    SdkFingerprint(format!("{sdk}+ctx.{}", *CONTRACT))
}

/// One code step, as the type checker sees it with the rest of its routine.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckFile {
    /// The sub-routine the step belongs to; none for the routine's own.
    pub sub_routine: Option<SubRoutineId>,
    /// Which code step of its routine or sub-routine, counted in order from
    /// zero.
    pub index: usize,
    /// The step's title.
    pub title: String,
    /// The file name it is checked under, e.g. `step_0.ts`, or
    /// `sub_check_replies_0.ts` for a sub-routine's.
    pub name: String,
    /// Its source, with a module-scoped `StepContext` appended that types
    /// `steps`. Appended last, so diagnostics keep the source's lines.
    pub source: String,
}

impl RoutineProgram {
    /// Give every code step without an id one, from its title, unique in the
    /// routine, so its output reaches later
    /// steps. Existing ids stay.
    /// Each sub-routine's steps are named the same way, unique in it.
    pub fn assign_step_ids(&mut self) {
        let mut taken: HashSet<String> = HashSet::new();
        collect_ids(&self.steps, &mut taken);
        assign(&mut self.steps, &mut taken);
        for definition in &mut self.sub_routines {
            let mut taken: HashSet<String> = HashSet::new();
            collect_ids(&definition.steps, &mut taken);
            assign(&mut definition.steps, &mut taken);
        }
    }

    /// Every code step's check file: the routine's own in program order,
    /// then each sub-routine's. Each declares `steps` with the outputs of
    /// the steps before it in its routine, `inputs` with its routine's
    /// inputs, and the routine's own steps `subRoutines` with what each
    /// sub-routine's spawn takes.
    pub fn check_files(&self) -> Vec<CheckFile> {
        let mut walk = Walk {
            inputs: inputs_type(&self.inputs),
            spawners: spawners_type(&self.sub_routines),
            ..Walk::default()
        };
        walk.steps(&self.steps);
        for definition in &self.sub_routines {
            let mut nested = Walk {
                sub_routine: Some(definition.id.clone()),
                inputs: inputs_type(&definition.inputs),
                // A spawned routine holds no definitions, so its steps spawn
                // siblings through `macro.routines.spawn`.
                spawners: spawners_type(&[]),
                ..Walk::default()
            };
            nested.steps(&definition.steps);
            walk.files.append(&mut nested.files);
        }
        walk.files
    }
}

/// The TypeScript object type of a routine's inputs, as its code reads
/// them: every one set, its default when the spawn gave none.
fn inputs_type(inputs: &[RoutineInput]) -> String {
    let fields: Vec<String> = inputs
        .iter()
        .map(|input| format!("{}: {}", input.name.as_str(), input.kind.ts_type()))
        .collect();
    format!("{{ {} }}", fields.join("; "))
}

/// The TypeScript type of `subRoutines`: what spawning each takes. An input
/// with a default may be left out, and `inputs` with it when every one has.
fn spawners_type(definitions: &[SubRoutineDefinition]) -> String {
    let fields: Vec<String> = definitions
        .iter()
        .map(|definition| {
            let inputs: Vec<String> = definition
                .inputs
                .iter()
                .map(|input| {
                    let optional = if input.value.is_some() { "?" } else { "" };
                    format!(
                        "{}{optional}: {}",
                        input.name.as_str(),
                        input.kind.ts_type()
                    )
                })
                .collect();
            let required = definition.inputs.iter().any(|input| input.value.is_none());
            let optional = if required { "" } else { "?" };
            format!(
                "{}: RoutineSubRoutine<{{ inputs{optional}: {{ {} }} }}>",
                definition.id,
                inputs.join("; ")
            )
        })
        .collect();
    format!("{{ {} }}", fields.join("; "))
}

fn collect_ids(steps: &[Step], taken: &mut HashSet<String>) {
    for step in steps {
        let id = match step {
            Step::Code(code) => code.id.as_ref(),
            Step::Agent(_) => None,
        };
        if let Some(id) = id {
            taken.insert(id.as_str().to_owned());
        }
    }
}

fn assign(steps: &mut [Step], taken: &mut HashSet<String>) {
    for step in steps {
        match step {
            Step::Code(code) if code.id.is_none() => code.id = Some(unique(&code.title, taken)),
            Step::Code(_) | Step::Agent(_) => {}
        }
    }
}

/// A step id from `name`: lowercase words joined by `_`, starting with a
/// letter, at most 32 characters, numbered when taken.
fn unique(name: &str, taken: &mut HashSet<String>) -> StepId {
    let mut slug = String::new();
    // `HasRead` → `has_read`: a capital after a lowercase letter starts a word.
    let mut previous_lower = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if c.is_ascii_uppercase() && previous_lower && !slug.ends_with('_') {
                slug.push('_');
            }
            previous_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
            slug.push(c.to_ascii_lowercase());
        } else {
            previous_lower = false;
            if !slug.is_empty() && !slug.ends_with('_') {
                slug.push('_');
            }
        }
    }
    let mut base = slug.trim_matches('_').to_owned();
    if !base.starts_with(|c: char| c.is_ascii_lowercase()) {
        base = format!("step_{base}");
    }
    // Room for a `_N` suffix; a long name ends on a word.
    if base.len() > 28 {
        let cut = base[..28].rfind('_').filter(|&at| at >= 8).unwrap_or(28);
        base.truncate(cut);
    }
    let base = base.trim_end_matches('_').to_owned();
    // The base is a valid id, so the first free candidate is one; the loop
    // ends at it.
    let mut number = 1;
    loop {
        let candidate = if number == 1 {
            base.clone()
        } else {
            let suffix = format!("_{number}");
            let keep = base.len().min(32_usize.saturating_sub(suffix.len()));
            format!("{}{suffix}", base[..keep].trim_end_matches('_'))
        };
        number += 1;
        if taken.contains(&candidate) {
            continue;
        }
        if let Ok(id) = StepId::try_from(candidate.clone()) {
            taken.insert(candidate);
            return id;
        }
    }
}

#[derive(Default)]
struct Walk {
    /// The sub-routine walked; none for the routine's own steps.
    sub_routine: Option<SubRoutineId>,
    /// The TypeScript type of its `inputs`.
    inputs: String,
    /// The TypeScript type of its `subRoutines`.
    spawners: String,
    files: Vec<CheckFile>,
    /// The code steps a step at the current position can read, by id and
    /// file, in order.
    visible: Vec<(StepId, String)>,
}

impl Walk {
    fn steps(&mut self, steps: &[Step]) {
        for step in steps {
            match step {
                Step::Code(code) => {
                    let index = self.files.len();
                    let name = match &self.sub_routine {
                        Some(id) => format!("sub_{id}_{index}.ts"),
                        None => format!("step_{index}.ts"),
                    };
                    let mut source = code.source.clone();
                    if !source.ends_with('\n') {
                        source.push('\n');
                    }
                    source.push_str(&format!(
                        "type StepContext = RoutineStepContext<{}, {}, {}, {}>;\n",
                        self.outputs(),
                        knobs(code),
                        self.inputs,
                        self.spawners,
                    ));
                    // The runner calls the module's `main` export with the
                    // context; a step without it, or one taking something
                    // else, would fail every run.
                    source.push_str(&format!(
                        "(undefined as unknown as typeof import('./{name}')['main']) satisfies (context: StepContext) => unknown;\n"
                    ));
                    self.files.push(CheckFile {
                        sub_routine: self.sub_routine.clone(),
                        index,
                        title: code.title.trim().to_owned(),
                        name: name.clone(),
                        source,
                    });
                    if let Some(id) = &code.id {
                        self.visible.push((id.clone(), name));
                    }
                }
                Step::Agent(_) => {}
            }
        }
    }

    /// The TypeScript object type of the outputs visible here.
    fn outputs(&self) -> String {
        let fields: Vec<String> = self
            .visible
            .iter()
            .map(|(id, file)| {
                format!("{id}: StepOutput<Awaited<ReturnType<typeof import('./{file}')['main']>>>")
            })
            .collect();
        format!("{{ {} }}", fields.join("; "))
    }
}

/// The TypeScript object type of a step's knobs. Their values aren't in it,
/// so changing a value doesn't change what the step is checked against.
fn knobs(code: &CodeStep) -> String {
    let fields: Vec<String> = code
        .knobs
        .iter()
        .map(|knob| format!("{}: {}", knob.name(), knob.ts_type()))
        .collect();
    format!("{{ {} }}", fields.join("; "))
}

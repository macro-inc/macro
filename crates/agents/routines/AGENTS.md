# routines

## What it is

Part of the agent sessions feature. Validated routine (scheduled-action)
commands and AI tools for agents to schedule themselves or another
persona/model to run later.

## Start here

- `core/src/lib.rs`: `RoutineConfiguration` — name, `triggers`
  (`RoutineTrigger`: `Once`, `Cron` or activity `Event`s) and `steps` (a
  [`routine_program`](../routine_program/AGENTS.md) program, sent as a JSON
  string) — the validated command shape. `requiredApps` and
  `dangerouslyOperateAsUser` (code steps write as the user; set only when the
  user explicitly asks) keep their saved values when an update omits them. `deserialize_configuration` still
  accepts the old single-agent input (`instructions`, `target`, `schedule`)
  and turns it into one agent step.
- `inbound/src/lib.rs`: the AI toolset exposed to MCP and embedded agents.
- `inbound/src/create_routine.md`: `CreateRoutine`'s description — triggers, the two
  step types (code and Ask AI) and a worked example, which a test parses and
  the harness's real-Deno test type-checks. Its code-step section is
  `routine_program`'s `code_steps.md`, appended at compile time and shared
  with the scheduler's drafter and the Compose Routines skill; edit it there.
- `CreateRoutine` tells agents to use `m-document-mention` with the routine ID,
  name, and `blockName: "routine"` in replies.
- `outbound/src/lib.rs`: the HTTP client to the owning scheduled-action service.
  Distinguishes 402 `routine_limit_reached` (tells the agent to explain the
  plan cap without pausing or deleting routines unasked) from AI allowance
  402s, and reads a run's 422 `apps_not_connected` / `apps_unsupported`
  refusal (or one with a code it doesn't know) for its explanation; other
  422s stay plain text.

The tools reach the scheduler with the internal key, not a session's
credential, so a routine `CreateRoutine` makes is always top-level, and
`ListRoutines` returns top-level routines only. Sub-routines come from a
routine run's code step (`subRoutines.<id>.spawn`, from the definitions on
the routine's task, or `macro.routines.create`) or agent session; see
`crates/agents/scheduled_action/AGENTS.md`.

## Scope

- Owns: routine command validation and the agent-facing tools to create/manage
  them.
- Not here: the cron engine and durable schedule storage, owned by the
  scheduled-action service this crate's `outbound` calls into.

## Boundaries

- Depends on: `ai_toolset`, `macro_authorization`, `macro_user_id`,
  `routine_program` (the step model and its validation).
- Used by: `agent_tools`.

## Recipes

- Add a routine tool: `core/src/lib.rs` (command/schema) → `outbound/src/lib.rs`
  (HTTP call) → `inbound/src/lib.rs` (tool registration).

## Checks

- `cargo test -p routines_core -p routines_inbound -p routines_outbound` (`SQLX_OFFLINE` unset).

## Related

- Skill: `create-ai-tool` · Rules: `.agents/rules/rust/architecture.md`

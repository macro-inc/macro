# routine_program

## What it is

Routines: the typed program a routine runs. A stored task is either
`{"steps": [...], "mcp_servers": [...]}` or the legacy single agent task
(`AgentTask`), which loads as one agent step. Pure data and rules; no I/O.

## Start here

- `src/model.rs`: steps (code and agent, run in order), `AgentTask`,
  `RoutineTask`, `RoutineProgram::from_task`.
- `src/contract.rs`: the code-step contract: `CODE_STEPS`
  (`src/code_steps.md`, the one guide CreateRoutine, the drafter and Compose
  Routines read), `STEP_CONTEXT`, `code_version`, `check_files`.
- `src/knob.rs`: knobs (values the owner changes without new code) and step
  sentence slots.
- `src/catalog.rs` + `src/catalog/`: Macro's checked routine catalog.
- `src/validate.rs`: save-time rules and `limits`.

## Scope

- Not here: running programs → `crates/scheduled_action/src/domain/program_runner.rs`;
  running and type-checking code → `services/agent_harness_service/src/routine_code.rs`
  over `crates/code_execution`; trigger conditions →
  `crates/scheduled_action/src/domain/event_runs/condition.rs`.

## Boundaries

- Used by: `scheduled_action`, `routines`, `system_skills`, and via the
  scheduler's generated clients the SDK and the web editor
  (`apps/web/src/features/routines/core/routine-steps.ts`).

## Recipes

- Add a limit: `limits` in `src/validate.rs` → its `ProgramError`.
- Add, rename or remove a catalog routine: place it in every routines answer
  key under `crates/suggestion_generation/bench/personas/` (the bench refuses
  to run otherwise). Marking one `example` lengthens the drafter prompt: run
  the drafting eval first.
- Change what `main` receives: `STEP_CONTEXT` and `src/code_steps.md` →
  `run_context` in `program_runner.rs`. The version changes, so saved code is
  re-checked before its next run.

## Checks

- `cargo test -p routine_program`
- Changed task types: regenerate the scheduler spec, the web client and the
  SDK (`crates/scheduled_action/src/swagger/test.rs` checks `task` is typed).

## Gotchas

- `STEP_CONTEXT` must keep type-checking what the guide taught before, or
  saved code is rewritten; a field added to the message JSON
  (`crates/scheduled_action/src/outbound/event_content.rs`) is added to the
  type. Deprecated fields such as `thread_id` stay.
- There are no branches; code decides inside itself (`macro.ai.decide`).
- `sdk` is written by the scheduler after type-checking; never trust a
  client's value.
- Code steps are checked together: a later step imports earlier steps'
  return types, so changing one step's return can fail a later one.
- A program with `mcp_servers` needs an agent step.
- `dangerously_operate_as_user` changes only code steps' attribution; only the
  owner sets it, and drafts and shared templates drop it.
- Entity knobs reach code as `{"$entity": {type, id}}` and become SDK handles
  in the harness bootstrap; a new kind needs its factory in both
  (`EntityKind::factory`) and in the web app's `PICKABLE_ENTITY_TYPES`.
- Only a code routine that affects no one else, on a workspace-wide event
  with no setup, may be `safe_default`; catalog tests enforce it.
- A single agent task keeps the rules it was saved under (`validate()` skips
  newer instruction limits); adding steps makes it a program with every limit.
- `RoutineModelId` rejects blank models while parsing, so `from_task` fails
  before validation.

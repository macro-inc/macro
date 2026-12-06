# routine_program

The typed program a routine runs: `{"steps": [...], "mcp_servers": [...]}` or
the legacy single `AgentTask`, which loads as one agent step. Pure data and
rules, no I/O. `src/code_steps.md` (`CODE_STEPS`) is the one code-step guide
CreateRoutine, the drafter and Compose Routines read. Runs happen in
`scheduled_action`'s `program_runner.rs`; code runs in the harness.

## Checks

- Changed task types: regenerate the scheduler spec, the web client and the
  SDK (`crates/ai/routines/scheduled_action/inbound/src/swagger/test.rs`
  checks `task` is typed). History's `StepRecord` (`src/plan.rs`) is opaque
  JSON there, so changing it regenerates nothing.
- Catalog routine added, renamed or removed: update every routines answer key
  under `crates/ai/suggestions/suggestion_generation/bench/personas/` (the bench refuses to
  run otherwise). Marking one `example` lengthens the drafter prompt: run the
  drafting eval first.

## Gotchas

- An Ask AI `StepRecord` may carry the final reply and tool counts for the
  runs page; older records lack them, so both stay optional.
- `STEP_CONTEXT` must keep type-checking what the guide taught before, or saved
  code is rewritten. A field added to the message JSON
  (`scheduled_action`'s `outbound/event_content.rs`) is added to the type;
  deprecated fields such as `thread_id` stay. Changing what `main` receives
  bumps `code_version`, so saved code is re-checked before its next run.
- There are no branches; code decides inside itself (`macro.ai.decide`).
- The scheduler writes `sdk` after type-checking; never trust a client's value.
- Code steps are checked together: a later step imports earlier steps' return
  types, so changing one step's return can fail a later one.
- A program with `mcp_servers` needs an agent step.
- `dangerously_operate_as_user` changes only code steps' attribution; only the
  owner sets it, and drafts and shared templates drop it.
- Entity knobs reach code as `{"$entity": {type, id}}` and become SDK handles
  in the harness bootstrap; a new kind needs its factory in both
  (`EntityKind::factory`) and in the web app's `PICKABLE_ENTITY_TYPES`.
- Only a code routine that affects no one else, on a workspace-wide event with
  no setup, may be `safe_default`; catalog tests enforce it.
- A single agent task keeps the rules it was saved under (`validate()` skips
  newer instruction limits); adding steps makes it a program with every limit.
- `RoutineModelId` rejects blank models while parsing, so `from_task` fails
  before validation.

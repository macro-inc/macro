# routines

Validated routine (scheduled-action) commands and the AI tools agents use to
schedule themselves or another persona or model to run later. The cron engine
and schedule storage belong to the scheduled-action service that
`src/outbound.rs` calls; the step model is `crates/ai/routines/routine_program`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- The tools reach the scheduler with the internal key, not the session's
  credential, so a routine `CreateRoutine` makes is always top-level and
  `ListRoutines` returns top-level routines only. Sub-routines come from a
  run's code step or an agent session (see `crates/ai/routines/scheduled_action`).
  Inside a routine run's session the host sets `RoutineToolContext.cascade`,
  and the client sends it (`INTERNAL_CASCADE_HEADER`), so routines the tools
  start or arm continue the run's chain and are refused for a cycle.
- `requiredApps` and `dangerouslyOperateAsUser` (code steps write as the user;
  set only when the user explicitly asks) keep their saved values when an
  update omits them.
- `deserialize_configuration` still accepts the old single-agent input
  (`instructions`, `target`, `schedule`) and turns it into one agent step.
- `src/create_routine.md` is `CreateRoutine`'s description: a test parses its
  example and the harness's real-Deno test type-checks it. Its code-step
  section is `routine_program`'s `code_steps.md`, appended at compile time and
  shared with the drafter and the Compose Routines skill; edit it there.
- Replies mention a created routine with `m-document-mention` (routine id,
  name, `blockName: "routine"`).
- 402 `routine_limit_reached` tells the agent to explain the plan cap without
  pausing or deleting routines unasked; AI allowance 402s are separate. A
  run's 422 `apps_not_connected` / `apps_unsupported` (or an unknown code) is
  read for its explanation; other 422s stay plain text.

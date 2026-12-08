# scheduled_action_core

The domain: models, ports and services. No I/O. Family guide: [`scheduled_action`](../AGENTS.md).

## Map

- `appearance`: A routine appearance write and its history policy.
- `catalog`: The routine catalog as clients offer it: each of Macro's routines with its trigger in the owner's time zone, a…
- `code_check`: Code steps are type-checked against the SDK and the step contract before a routine is saved, and the saved tas…
- `code_upgrade`: Bring a routine's code to the SDK the executor has now, before a run uses it.
- `drafts`: AI drafts a routine, or one step of one, from a person's words.
- `event_rollout`: Who may use event triggers, decided per routine owner by a PostHog flag.
- `event_runs`: Durable event-run contracts.
- `event_trigger`: Routine-owned event eligibility and exact selector matching.
- `execution`
- `knob_entities`: The items a routine's entity knobs name, checked as its owner: on save, so a routine never stores one they can…
- `lambda`: Tracked, cancellable cron actions implemented by Rust closures.
- `models`
- `ports`
- `program_runner`: Run a routine's program: its steps in order, running code and handing off to its agent.
- also: `read_service`, `routine_limit`, `run_stops`, `service`, `suggestions`, `target_runner`, `target_validation`, `templates`, `trace_context`

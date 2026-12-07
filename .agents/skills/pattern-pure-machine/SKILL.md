---
name: pattern-pure-machine
description: "How stateful backend logic with phases, timers, retries, leases or racing writers is written here — a pure synchronous state machine (also called a sync core or sans-IO core) driven by a thin async shell. Load before writing or changing a worker loop, lease, claim/run, sync cursor, lifecycle, or any code with `select!`, timeouts, backoff or `FOR UPDATE` deciding what happens next."
---

# Pure machine pattern

A pure machine is `transition(&State, &Input, &Context) -> Result<(State, Vec<Effect>), _>`:
plain data in, plain data out, no `async`, no I/O, no clock, no randomness, no minted ids. A thin
shell owns the channels, locks, timers and adapters. It carries out each `Effect` in order and
feeds back what it found as the next `Input`. Policy lives in the machine and only the doing
lives in the shell, so every rule is a microsecond table test and every interleaving can be
simulated with proptest.

## Role model

`crates/ai/sessions/agent_harness`: `core/src/service/worker.rs`, the session command worker. The machine is in
`worker.rs`, its tests in `worker/test.rs`, and its shell is `run_session_worker` in
`service/queue.rs`. Copy its shape: a `Phase` enum, an exhaustive `(phase, input)` match,
`next_deadline()` plus `Input::Tick` for time, an `invariants()` check, and a proptest world
simulation.

For machines whose state lives in a row, copy the shell of `hosted_runtimes`:
`outbound/pg/apply.rs` locks the row, runs `domain::lifecycle::transition`, and writes the state,
the outbox effects and the timers in one transaction. Do not copy the decisions it still makes
outside the machine (the `runtime_update_pending` rejection, `setup.advance`): those facts belong
in `Context`.

## How we do it

- **Use it when** two or more of these hold: more than 3 phases; timers, deadlines, backoff,
  leases or heartbeats; several actors touching one entity; effects that must happen once; a fix
  history of races, stalls or double runs. **Don't use it** for CRUD, read paths, or a single
  decision. A one-shot decision is a plain `decide(snapshot, now) -> Plan` function.
- **Names:**
  - `State`: plus a `Phase` enum whose variants carry only the data valid in that phase.
  - `Input`: facts, either arrivals or the answers to effects.
  - `Effect`: data, never closures.
  - `Context`: `now`, plus facts the shell read under the same lock.
  - `Rejected`: a request that doesn't apply, answered to the caller.
  - `Unexpected`: an input the phase never asked for, which is a shell bug.
  - Derive `Debug, Clone, PartialEq, Eq` so tests compare whole values.
- **Time:** `now` arrives in `Context`.
  - In-memory machines keep an absolute deadline in the phase, expose `next_deadline()`, and take
    `Input::Tick`. A tick before the deadline is a no-op.
  - Persisted machines emit `ScheduleTimer { kind, at }` into the outbox instead.
  - Stale and duplicate timers must be harmless.
- **Ids:** the shell mints them and passes them in.
- **Retries:** attempt counts and backoff are `State`. The shell only waits.
- **Facts:** gather them eagerly into `Context` by default. When they are expensive and the order
  they are checked in is observable, the machine asks for one at a time:
  `Effect::Ask(Check)` → `Input::Answered(Fact)`. The role model's `AskRetryPolicy` → `RetryPolicy`
  works this way. Rules for asking:
  - `Check` and `Fact` are closed enums.
  - Only one ask is open at a time, and the phase records it.
  - Facts gathered across asks are not a snapshot. Re-check them at commit when they must agree.
- **Shells, pick one:**
  - **In-memory actor:** one task owns `State` and `select!`s over the channel and the next
    deadline.
  - **Persisted:** row lock or `version` CAS → `transition` → state + outbox + timers in one
    transaction. Effects leave through the outbox after commit, never under the lock. Another
    entity is reached through its own timer or outbox row.
  - **Decide-then-commit:** a snapshot, then a pure plan, then a fenced commit that re-checks.
- **Shell rules:** the shell has no `if` that encodes policy. Its loop is `match effect`, then
  `transition`, then `extend`. An `Unexpected` logs an error and ends the loop.
- **Tracing:** one event or span per step, named `<domain>.transition` (for example
  `agent.session.worker.transition`), with only the `input`, `from` and `to` tags and the effect
  count (via `strum::IntoStaticStr`). Never record payloads (CS-55). A persisted machine stores
  the `traceparent` it was born under in `State`, so effects continue the trace.
- Keep the machine in `core/src/<area>/<machine>.rs`, with tests in `<machine>/test.rs`. Make a
  crate only when a second consumer, such as wasm or macrod, needs it.

## Rules

- CS-75 in [`rust/architecture.md`](../../rules/rust/architecture.md). Add every new machine
  file to the `files:` list of ast-grep `rust-pure-machine`.
- CS-13 (one flat enum, not nested options), CS-49 (sibling `test.rs`), CS-68 (no
  `#[non_exhaustive]`), CS-22 and CS-55 (tracing).
- [`observability.md`](../../rules/observability.md): async work parents on the span that
  started it.

## Gotchas

- `#![no_std]` is optional hardening for small leaf machines, not the pattern. `workspace-hack`
  turns on chrono's clock and uuid's v4 for every crate, so `no_std` does not stop
  `Utc::now()` or `Uuid::new_v4()` reaching through a dependency. The lint and the determinism
  test are the guards.
- A dependency can read the clock inside its own function (for example `cron`'s `upcoming(tz)`).
  Pass `now` to an `after(now)` variant instead.
- Use `BTreeMap` or `BTreeSet` wherever iteration order can reach effects or state.
- Write every `(phase, input)` pair that can't happen explicitly. A `_ =>` arm would swallow the
  next new input.
- Keep effects in order. "Retire, then reply, then exit" is behaviour.

## Test

1. **Table tests** in `<machine>/test.rs`: one full, literal `(state, input, context) → (state, effects)`
   per rule, with no tokio, no fakes and no helper DSL.
2. **A proptest world**: script arrivals, answers and races on a virtual clock, drive
   `transition` the way the shell would, and assert `invariants()` plus the domain's safety
   properties after every step. Commit `proptest-regressions/`.
3. **Determinism**: run the same world twice and assert the same steps.
4. **The shell**: a few existing async or `sqlx::test` tests prove the wiring. Don't re-test
   policy there.
5. `cargo test -p <crate> --lib <machine>`, then `ast-grep test --filter rust-pure-machine`.

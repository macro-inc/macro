# metering_core

The pure core of the metered-gateway pattern (MACRO-7312). One paid
upstream call is a state machine (`call::transition`):
- checks asked one at a time in the gateway's order (`admission`);
- forwarded;
- metered by the gateway's `MeterRule` (`meter`);
- settled exactly once.

The shell (the gateway) gathers facts, keeps time and runs the effects.

## Scope

- Owns: check order and typed refusals, meter rules and unmetered reasons,
  the per-call phases, drain and shutdown deadlines.
- Not here: wire dialects, keys, HTTP, pricing (`ai_usage`), admission
  policy (`ai_billing`), and recording.

## Rules

- No I/O, clock, randomness or tasks. Time arrives in `Context`, ids in
  inputs. `clippy.toml` bans the ambient calls.
- Matches over `(Phase, Input)` stay exhaustive with no `_` arm.
- A gateway moving onto the core keeps its order and rule, so no bill and no
  wire byte changes.

## Checks

- `just rust-test -p metering_core`. The proptest pins the invariants: one
  forward, one settle per forwarded call, ordered checks, determinism.

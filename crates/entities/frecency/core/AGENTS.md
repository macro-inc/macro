# frecency_core

Shared infrastructure for Search/Soup ranking and other item lists: frecency (frequency + recency) scoring. This crate holds the models, the storage and time ports, and the services that record events, aggregate them and read the top entities. The Postgres storage is `crates/entities/frecency/outbound`; the polling worker is `crates/entities/frecency/inbound`. Family guide: [`frecency`](../AGENTS.md).

## Map

- `models`: This crate provides the utilities to compute aggregate frecency scores from some input event
- `ports`: This module defines all of the ports that the frecency domain requires
- `services`: This module defines the services that are exposed by this crate

## Start here

- `src/models.rs`: the score model and decay parameters.
- `src/services.rs`: the scoring/ranking logic.
- `src/ports.rs`: `AggregateFrecencyStorage`, `TimeGetter` and the event ports.

## Scope

- Owns: frecency computation.
- Not here: persistence → `frecency_outbound`; what gets ranked or how it's
  displayed — callers combine this with their own entity filters.

## Boundaries

  services are behind the `ports` feature; `mock` adds mockall mocks.
  crates, composition roots and
  `agent_tools`.

## Recipes

- Add a new signal to the score: `src/models.rs` → `src/services.rs` →
  `frecency_outbound`'s `../outbound/src/postgres.rs`.

## Checks

- `just rust-test -p frecency_core --all-features`

## Related

- Rules: `.agents/rules/rust/db.md`

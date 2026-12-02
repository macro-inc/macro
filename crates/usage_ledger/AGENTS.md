# usage_ledger

## What it is

One ledger for metered use that is not a model call (the usage metering
spec, mac-goz5.53), starting with a teammate's computer minutes and its
Deadsimple mail calls. Each use is priced once, when recorded, in integer
micro-dollars, and never changed. Each SKU names the bill that pays for it
(`Pool`). Model calls stay in `crates/ai_usage` for now.

## Start here

- `src/domain/models.rs`: `Sku` (every SKU a producer records), `UsageKind`,
  `Pool`, `EntityType`, `IdempotencyKey`, `NewUsage`, `RecordedUsage`.
- `src/domain/ports.rs`: `UsageLedger::record`, for producers;
  `UsagePrices::list_price`, the rate a screen shows; `UsageTotals::totals`,
  a teammate's use per SKU over a period (its month for Costs and the
  spending limit), from the hourly rollups.
- `src/outbound/pg.rs`: the record transaction (price, event, hourly
  rollup) and the list price read.

## Scope

- Owns: `usage_sku`, `usage_price`, `usage_event`, `usage_rollup_hour`.
- Not here: AI usage and its allowance → `crates/ai_usage`,
  `crates/ai_billing`; the producers record from their own crates through
  a port of their own.

## Checks

- `cargo test -p usage_ledger --all-features` (`SQLX_OFFLINE` unset, migrated
  DB).

## Gotchas

- A new SKU is a `Sku` variant plus its `usage_sku` row, and a
  `usage_price` row, in the producer's migration. A SKU with no price in
  effect is `Unpriced`, never recorded free.
- The event id is UUIDv5 of the producer's key: a repeat answers the first
  record (`replayed`), even stamped at another time; the same key for a
  different SKU, quantity or payer is `Conflict`.
- Events and rollups have no foreign keys: they are billing records, kept
  after their team, payer or agent is deleted.
- Metrics: `usage_ledger.records` (by SKU and outcome), and
  `usage_ledger.cost_micros` and `.price_micros` (by SKU, pool, billable).
- The price is the one in effect at `occurred_at`, the team's own before the
  list price.
- `billable` is a set customer price on a resellable SKU. A NULL customer
  price, or a non-resellable SKU, is recorded at its cost and never billed.
- `usage_event` is append-only: a trigger refuses UPDATE and DELETE.
- `usage_sku.unit`, `.pool` and `usage_event.entity_type` are Postgres
  enum types (`usage_unit`, `usage_pool`, `usage_entity_type`) mapped to the
  Rust enums through `sqlx::Type`; a new value is `ALTER TYPE ... ADD
  VALUE`. A SKU's kind is the part of its name before the first dot.
- High-volume producers sum before they record (one event per computer
  per minute, never per sample).
- The hourly rollups are kept from the first event, so their readers need
  no backfill. `totals` reads whole hours, from `from`'s hour up to `to`,
  on `usage_rollup_hour_agent_idx`.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`

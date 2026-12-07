# usage_ledger

One ledger for metered use that is not a model call, starting with a teammate's
Deadsimple mail calls. Each use is priced once, when recorded, in integer
micro-dollars, and never changed. Each SKU names the bill that pays for it
(`Pool`). Model calls stay in `ai_usage`. Owns `usage_sku`, `usage_price`,
`usage_event`, `usage_rollup_hour`. Layers: `core`, `outbound`; producers
record from their own crates through a port of their own.

## Checks

- `cargo test -p usage_ledger_core -p usage_ledger_outbound` (`SQLX_OFFLINE`
  unset, migrated DB).

## Gotchas

- A new SKU is a `Sku` variant plus its `usage_sku` and `usage_price` rows in
  the producer's migration. A SKU with no price in effect is `Unpriced`, never
  recorded free.
- The event id is UUIDv5 of the producer's key: a repeat answers the first
  record (`replayed`), even stamped at another time; the same key for another
  SKU, quantity, team, payer, agent or entity is `Conflict`. `occurred_at` is
  cut to microseconds before pricing, as Postgres stores it.
- The price is the one in effect at `occurred_at`, the team's own before the
  list price. `price_micros` is that price (0 with no customer price);
  `billable` (`models::billable`) needs a customer price, a resellable SKU and
  a pool that is not `absorbed` (a CHECK on `usage_event` too).
- The pool is fixed on the event and its rollup row when recorded; moving a
  SKU to another pool changes only later events.
- Events, rollups and prices have no foreign keys to teams or users: they are
  billing records, kept after their team, payer or agent is deleted.
- `usage_event` is append-only: a trigger refuses UPDATE and DELETE.
- `usage_unit`, `usage_pool`, `usage_entity_type` are Postgres enums, bound
  as text to the core's strum enums; a new value is `ALTER TYPE ... ADD VALUE`.
- High-volume producers sum before they record: one event per unit of time.
- Hourly rollups are kept from the first event, so their readers need no
  backfill; each reader adds the index its read needs.
- Metrics: `usage_ledger.records` (by SKU and outcome), `.cost_micros` and
  `.price_micros` (by SKU, pool, billable).

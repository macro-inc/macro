# properties

Entity properties: definitions, options (including tags), values and CRM
pipeline/stage definitions. Publishes mutations to `macro.properties`; read
`README.md` before changing property or option writes. Soup owns sort/group SQL;
keep definition authorization consistent across filtering, grouping and sorting.

## Checks

- `cargo test -p properties` (local MacroDB).
- `cargo test -p properties --no-default-features --features outbound`: the
  outbound-only build other services depend on.
- `cargo check -p properties --lib --no-default-features --features outbound`:
  verify SQL types without dev-dependency feature unification.

## Gotchas

- Read the task-dependency write and completion contract in [README.md](README.md); keep its permission and event rules there.
- Cleanup locks task/document roots and discovered neighbors despite missing subtype metadata; validate discovery and publish surviving endpoint receipts after commit.
- Await link transactions through COMMIT; use statement and lock timeouts, not an outer Tokio deadline that loses committed reciprocal receipts.
- Treat malformed pre-write neighbor values as absent in cleanup; decode canonical post-write values strictly.
- Enforce definition access in `service_impl/visibility.rs` for value reads
  and writes: personal fields follow their owner, team fields require membership,
  and database columns inherit row access. Clear-all is internal cleanup only.
  Duplicate bulk targets intersect every supplied viewer's definition scope.
  `activity_visibility.rs` applies that same policy to retained activity values.

- `get_property_values` reads explicit definition ids on one authorized
  entity; empty ids return nothing, never the whole catalog.
- `src/outbound/record_merge.rs` moves merged CRM values in the domain's
  transaction, locking rows in key order.
- CRM records use `entity_access` CRM rules. Stage, Owner, Revenue
  (`COMPANY_DEAL_FIELD_UUIDS`) and team single-select `"Deal Stage"` are refused
  on writes (`reject_company_deal_field`, internal callers too) and omitted from
  reads until cleanup.
- A user or team definition can't take a built-in name: `ReservedName` (409)
  mirrors the `check_property_name_not_system` trigger, which would be a 500.
- Time logged is written only by `crates/time_tracking`; every value mutator,
  new ones included, calls `reject_derived_property` first.
- A Start Date never lands after the Due Date; whole days compare in the
  writer's zone, which only GraphQL `setEntityProperty.timeZone` sends.
- `ExternalChat` has no property-storage mapping; AI property and tag adapters
  omit legacy chat targets.
- `WholeDayDates` is the per-user `enable-whole-day-dates` rollout (on locally;
  PostHog elsewhere; off on missing client or failed load). Cache answers 1 min
  (10 s on failure); each load costs a PostHog call. When on, `SetEntityProperty`
  stores timeless dates at 00:00 UTC of the written date. Its description asks
  for midnight in the user's zone, with the rollout on or off. Import, task
  date firings and project templates read the same port.

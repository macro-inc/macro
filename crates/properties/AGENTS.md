# properties

Entity properties: definitions, options (including tags), per-entity values and
the CRM pipeline and stage definitions built on them. Publishes mutation events
to `macro.properties`; `README.md` is the event catalog, read it before changing
anything that writes a property or option. Soup's sort and group SQL stays in
Soup; keep property-definition authorization the same across filters, grouping
and sorting.

## Checks

- `cargo test -p properties` (local MacroDB).
- `cargo test -p properties --no-default-features --features outbound`: the
  outbound-only build other services depend on.

## Gotchas

- Read the task-dependency write and completion contract in [README.md](README.md); do not duplicate its permission and event rules here.
- Cleanup locks task/document roots and discovered neighbors even when subtype metadata is missing; validate discovery and publish surviving endpoint receipts only after commit.
- Await link transactions through COMMIT; rely on database statement and lock timeouts rather than an outer Tokio deadline that loses committed reciprocal receipts.
- Keep malformed pre-write neighbor values as absent metadata during cleanup; decode canonical post-write values strictly.
- Enforce definition access in `service_impl/visibility.rs` for value reads
  and writes: personal fields follow their owner, team fields require membership,
  and database columns inherit row access. Clear-all is internal cleanup only.
  Duplicate bulk targets intersect every supplied viewer's definition scope.
  `activity_visibility.rs` applies that same policy to retained activity values.

- `get_property_values` reads explicit definition ids on one authorized
  entity; empty ids return nothing, never the whole catalog.
- `src/outbound/record_merge.rs` moves a merged CRM record's values inside the
  merging domain's transaction, locking rows in key order.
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
- `WholeDayDates` is the per-user `enable-whole-day-dates` rollout (on locally,
  the PostHog flag elsewhere, off without a client or on a failed load). Answers
  are cached a minute (10 s after a failure): each load is a billed PostHog
  call. With it, `SetEntityProperty` stores a timeless date at 00:00 UTC of the
  written date. Its description tells callers to send midnight in the user's
  zone, right with the rollout on or off. Import, task date firings and
  project templates read the same port.

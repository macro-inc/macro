# properties

Entity property definitions, options, values and CRM stages. Publishes to
`macro.properties`; read `README.md` before changing writes. Soup owns sort/group
SQL; keep definition authorization consistent.
Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p 'properties_*'` (local MacroDB).
- `cargo test -p properties_outbound --no-default-features`: the outbound-only
  build other services depend on.

## Gotchas

- Read the task-dependency write and completion contract in [README.md](README.md); keep its permission and event rules there.
- Cleanup locks roots and discovered neighbors despite missing subtype metadata; validate discovery and publish surviving receipts after commit.
- Await link COMMIT; use statement and lock timeouts, never an outer Tokio deadline.
- Ignore malformed pre-write cleanup neighbors; decode post-write values strictly.
- Enforce definition access in `service_impl/visibility.rs` for value reads
  and writes: personal fields follow their owner, team fields require membership,
  and database columns inherit row access. Clear-all is internal cleanup only.
  Duplicate bulk targets intersect every supplied viewer's definition scope.
  `activity_visibility.rs` applies the same policy to retained activity values.
- Assignees rules for agents: README "Agents in Assignees".
- `get_property_values` reads explicit definition ids on one authorized
  entity; empty ids return nothing, not the catalog.
- `outbound/src/record_merge.rs` moves a merged CRM record's values inside the
  merging domain's transaction, locking rows in key order.
- CRM uses `entity_access` CRM rules. Legacy deal writes stay frozen only on
  Company (`reject_company_deal_field`, internal too); same-name task/contact
  selects stay writable. Hide Company values only when matching
  `crm_company_deal_copies`; Stage follows copy precedence (direct, mapping,
  label) with winning-source snapshot and non-null label matches (keep
  unresolved, renamed, uncopied/archived, non-company). Company listings use
  recorded retired ids, never "Deal Stage" alone.
- User/team definitions can't take a built-in name: `ReservedName` (409)
  mirrors `check_property_name_not_system` (which would 500).
- Time logged is written only by `crates/projects/time_tracking`; every value mutator,
  new ones included, calls `reject_derived_property` first.
- A Start Date never lands after the Due Date; whole days compare in the
  writer's zone, which only GraphQL `setEntityProperty.timeZone` sends.
- `ExternalChat` has no property-storage mapping; AI property and tag adapters
  omit legacy chat targets.
- `WholeDayDates` uses `enable-whole-day-dates` (on locally, PostHog elsewhere,
  off on missing client/failure). Cache 1 min, failures 10 s. When on, store
  timeless dates at 00:00 UTC; descriptions request the writer's midnight.
  Imports, task date firings and project templates read the same port.

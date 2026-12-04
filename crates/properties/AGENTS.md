# properties

## What it is

Part of the Databases and CRM features. Entity properties: definitions,
selectable options (including tags), per-entity values, and the CRM
pipeline and stage definitions built on them. Publishes property mutation
events to the `macro.properties` Kafka topic.

## Start here

- `README.md`: the published event catalog; read it before changing
  anything that writes a property or option.
- `src/domain/service.rs`, `src/domain/service_impl.rs`,
  `src/domain/ports.rs`: the service and the ports it composes.
- `src/domain/model.rs`: `EntityPropertiesKey` and `PropertyTargetKey`.
- `src/outbound/properties_pg_repo.rs` and the `src/outbound/*_queries.rs`
  files: Postgres adapters, one per concern.

## Scope

- Owns: property definitions, options and values, and tag promotion across
  entity types.
- Not here: the generic database engine (tables, columns, cells) →
  `databases`; notification delivery → `notification`.

## Boundaries

- Depends on: `entity_access`, `macro_event_broker`, `model_owner`,
  `notification` (optional, `outbound` feature).
- Used by: `databases`, `soup`, `crm`, `ai_tools`, `agent_trigger`,
  `messages`, `graphql_properties`, `properties_service` and several
  services.
- Soup's sort and group SQL stays in Soup; design property-definition
  authorization the same across filters, grouping and sorting.

## Recipes

- Add a property event: `src/domain/events.rs` → emit it in
  `src/domain/service_impl.rs` after the write succeeds → `README.md`'s event
  table.
- Add a query: `src/outbound/<concern>_queries.rs` → its sibling
  `src/outbound/<concern>_test.rs`.

## Checks

- `cargo test -p properties` (local MacroDB)
- `cargo test -p properties --no-default-features --features outbound`: the
  outbound-only build other services depend on.

## Gotchas

- `get_property_values` reads values for explicit definition ids on one
  authorized entity; empty ids return nothing, never the whole catalog.
- `src/outbound/record_merge.rs` moves a merged CRM record's values inside
  the merging domain's transaction, locking rows in key order; database cells
  move through the databases write path.
- CRM companies/contacts use `entity_access` CRM rules
  (`src/inbound/axum_router/test/crm_contact_access.rs`). Stage, Owner, Revenue
  (`COMPANY_DEAL_FIELD_UUIDS`), and team single-select `"Deal Stage"`
  (`is_company_deal_definition`) are refused on writes (`reject_company_deal_field`,
  internal callers too) and omitted from reads/listings until cleanup.
- A user or team definition can't take a built-in name:
  `PropertiesErr::ReservedName` (409) mirrors the
  `check_property_name_not_system` trigger, which would surface as a 500.
- Time logged (`SystemPropertyKey::TimeLogged`) is written only by
  `crates/time_tracking`; every value mutator calls `reject_derived_property`
  first, including new ones.
- A Start Date never lands after the Due Date
  (`src/domain/service_impl/start_and_due.rs`); whole days compare in the
  writer's zone, which only GraphQL `setEntityProperty.timeZone` sends.
- `ExternalChat` has no property-storage mapping, and AI property and tag
  adapters omit legacy chat targets.
- `domain::ports::WholeDayDates` is the per-user `enable-whole-day-dates`
  rollout (`outbound::whole_day_dates`: on for everyone on a local stack, the
  user's PostHog flag elsewhere, off without a flag client or when the load
  fails). Each user's answer is kept for a minute (ten seconds after a
  failed load), because every load is a billed remote PostHog call. With it,
  `SetEntityProperty` stores a date without a time at 00:00 UTC of the date
  as written, whatever offset it was written with, and asks only when that
  changes the value. Its description, which every user sees, says to send
  midnight in the user's zone, which names the right day with the rollout
  on or off. The import, the task date firings and project-template
  application read the same port.

## Related

- `.agents/rules/rust/architecture.md`, `crates/crm/AGENTS.md`

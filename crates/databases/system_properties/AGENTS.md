# system_properties

## What it is

Part of the shared properties feature — database operations for
system-managed properties: predefined properties (e.g. email attachments,
CRM stage definitions) that users apply to entities but cannot create or
delete. Consumed by CRM, projects, initiatives, and other entity-kind crates
for their fixed property catalogs.

## Start here

- `core/src/service.rs`: `SystemPropertiesServiceImpl`, the entry point for
  setting/reading system property values.
- `core/src/port.rs`: the repository port.
- `outbound/src/pgpool.rs`: the Postgres adapter.

## Scope

- Owns: the fixed catalog of system property definitions and the operations
  to attach their values to entities.
- Not here: user-defined properties → `crates/databases/properties`; CRM-specific
  property usage → `crates/databases/crm` (consumes this crate for stage definitions).

## Boundaries

- Depends on: `macro_user_id`, `macro_uuid`, `properties_types`, `sqlx`.
- Used by: `crates/databases/crm`, `crates/projects/project`, `crates/projects/folder`,
  `crates/comms/messages`, `crates/search/soup`, `crates/search/soup_realtime/inbound`, `crates/ai/agent_tools`,
  `crates/agents/agent_trigger`, `crates/search/item_filter_index`, `crates/projects/task_dedup`,
  `services/agent_harness_service`, `services/agent_trigger_service`,
  `services/email_service`, `crates/agents/scheduled_action`, `crates/projects/time_tracking`.

## Recipes

- Add a new system property: a line in `define_system_properties!`
  (`core/src/model/constants/system_property_key.rs`, with its test
  counts) → a migration seeding its `property_definitions` row at the same
  UUID → `core/src/port.rs` (repository method, if new storage shape) →
  `core/src/service.rs` → `outbound/src/pgpool.rs`.

## Gotchas

- Time logged (`0x16`) is derived: the sum of a task's `time_entry` rows,
  written only by `crates/projects/time_tracking` through `time_logged::write_task_time_logged`
  in its own transaction, under the task's advisory lock, with no property
  event. The properties service refuses every other write of it, and
  `copy_task_properties` leaves it off the copy, as it does Project.

## Checks

- `cargo test -p system_properties_core -p system_properties_outbound` (`SQLX_OFFLINE` unset).
- After query changes: `nix develop --command just prepare_db` from the repo root.

## Related

- Rules: `.agents/rules/rust/db.md`

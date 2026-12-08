# system_properties

System-managed properties (email attachments, CRM stages, Time logged, ...) that
users apply to entities but cannot create or delete; consumed by CRM, projects,
initiatives and other entity crates. User-defined properties are
`crates/databases/properties`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p system_properties_core -p system_properties_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- `src/domain/model/constants/system_property_key.rs` owns the task-only Blocked by (stable DependsOn key) and Blocking inverse catalog.
- Propagate completion-policy rejection as `SystemPropertyError::TaskCompletionBlocked`; leave unrelated SQL failures as database reports.
- Keep catalog UUIDs unique: Start Date `0x15`, Time logged `0x16`, Blocking `0x17`; mirror the migration and client constants.

- A new system property is a line in `define_system_properties!`
  (`core/src/model/constants/system_property_key.rs`, with its test counts)
  plus a migration seeding its `property_definitions` row at the same UUID.
- Time logged (`0x16`) is derived: the sum of a task's `time_entry` rows,
  written only by `crates/projects/time_tracking` through
  `time_logged::write_task_time_logged` in its own transaction, under the task's
  advisory lock, with no property event. The properties service refuses every
  other write of it, and `copy_task_properties` leaves it off the copy, as it
  does Project.

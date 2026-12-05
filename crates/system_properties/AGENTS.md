# system_properties

System-managed properties (email attachments, CRM stages, Time logged, ...) that
users apply to entities but cannot create or delete; consumed by CRM, projects,
initiatives and other entity crates. User-defined properties are
`crates/properties`.

## Checks

- `cargo test -p system_properties` (`SQLX_OFFLINE` unset).

## Gotchas

- `src/domain/model/constants/options/status.rs`: public `StatusOption` enum backed by the seven universally available builtin IDs and categories in `models_properties::shared::task_status`.
- Regenerate web builtin IDs and categories with `cargo run -q -p system_properties --example task_status_typescript > apps/web/src/features/property/task-statuses.generated.ts`, then format the generated file with the web formatter.
- Validate the exact source Status snapshot against supported builtin IDs before copying any properties; preserve the source and destination when validation fails.
- Backlog and Duplicate are supported builtin statuses without a feature gate; keep stored reads tolerant of unknown IDs.

- A new system property is a line in `define_system_properties!`
  (`src/domain/model/constants/system_property_key.rs`, with its test counts)
  plus a migration seeding its `property_definitions` row at the same UUID.
- Time logged (`0x16`) is derived: the sum of a task's `time_entry` rows,
  written only by `crates/time_tracking` through
  `time_logged::write_task_time_logged` in its own transaction, under the task's
  advisory lock, with no property event. The properties service refuses every
  other write of it, and `copy_task_properties` leaves it off the copy, as it
  does Project.

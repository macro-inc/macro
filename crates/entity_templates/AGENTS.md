# Entity templates

## What it is

Shared domain primitives for templates that create Macro entities, including tasks
and projects. Document/page templates are a separate feature.

## Start here

- `src/policy.rs`: current-membership ownership, visibility, management, and revision guards.
- `src/dates.rs`: tagged calendar defaults, bounded capture offsets, and checked calendar arithmetic.
- `src/configuration.rs`: reusable property defaults and common entity-field configuration.

## Scope

- Owns: entity-template policy and shared field/date rules.
- Not here: task/project CRUD, capture orchestration, or persistence → `crates/task_templates` and `crates/project_templates`.
- Not here: authoritative membership lookup → `crates/teams`.

## Boundaries

- Keep this crate independent of task/project services and database adapters.
- Hosts supply membership facts and select date anchors; this crate never reads a clock or time zone.
- Keep the existing `TaskTemplateConfiguration` OpenAPI identity for `EntityTemplateConfiguration`; the Rust extraction does not change stored JSON or client contracts.

## Checks

- `cargo test -p entity_templates`.
- `cargo test -p task_templates -p project_templates` against migrated local MacroDB.
- `cargo fmt --all -- --check` and `just check`.

## Gotchas

- An absent date object preserves legacy absolute values; explicit null members clear dates.
- Resolve calendar days rather than elapsed hours; project starters use project start for both offsets.
- Membership facts apply to the owning team and must be current.

## Related

- [Task templates](../../docs/guides/task-templates.md).
- [Project templates](../../docs/guides/project-templates.md).

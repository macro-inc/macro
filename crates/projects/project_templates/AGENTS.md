# Project templates

## Scope

Project-template ownership, capture policy, replay-safe application, and primary
PostgreSQL persistence. Projects are initiatives, not Drive folders. The
policy lives in `project_templates_core` and the Postgres stores in
`project_templates_outbound`.

## Start here

- `core/src/lib.rs`: typed configurations, revision guards, and authorization through `entity_templates::policy`.
- `core/src/capture.rs`: view-authorized capture, open-task filtering, and calendar offset conversion.
- `core/src/application.rs`: immutable plans, stable entity identities, reference fallbacks, assignees, and partial recovery.
- `outbound/src/lib.rs`: primary-backed template CRUD.
- `outbound/src/application.rs`: serialized application admission and monotonic progress; its separate, eight-connection guard pool cannot consume progress connections.
- `services/document_storage_service/src/service/project_templates.rs`: composition with owning initiative, documents, and properties services.

## Boundaries

- Reuse `entity_templates` for ownership, revisions, date arithmetic, property defaults, and the 120-Unicode-character `MAX_NAME_CHARACTERS` limit; depend on `task_templates_core` only for starter blueprints.
- Anchor both starter offsets to project start, or apply day if absent.
- Write whole days through `application::whole_day`: 00:00 UTC of the day when the applier has `enable-whole-day-dates` (decided once at admission and kept in the plan as `PreparedTask::calendar_days`), local midnight in the request's zone otherwise. Read dates with `DateValue::day_in` when applying (explicit values) and capturing, so a day held at 00:00 UTC is its own day in every zone. Legacy untagged defaults keep their instants.
- Keep entity access and capture decisions in domain services; adapters return authorized facts.
- Admit an immutable application snapshot before entity creation and reuse its IDs on every retry.
- Cap starters at 100, page template lists by creation order in batches of 100, and retain inline fields when a task-template reference becomes unavailable.
- Use owning-service ports for initiative, document, property, and team data; never query their tables here.

## Checks

- Run `cargo test -p project_templates_core -p project_templates_outbound` against migrated local MacroDB; `core/src/application/test.rs` covers the date planning without a database.
- Run `cargo fmt --all -- --check` and `just check`.
- Regenerate SQLx metadata and OpenAPI after contract/query changes.
- Measure changed queries and review migrations before committing.

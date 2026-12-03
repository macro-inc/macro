# Project templates

## Scope

Project-template ownership, capture policy, replay-safe application, and primary
PostgreSQL persistence. Projects are initiatives, not Drive folders. The
policy lives in `project_templates_core` and the Postgres stores in
`project_templates_outbound`; `project_templates` is their facade.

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
- Keep entity access and capture decisions in domain services; adapters return authorized facts.
- Admit an immutable application snapshot before entity creation and reuse its IDs on every retry.
- Cap starters at 100, page template lists by creation order in batches of 100, and retain inline fields when a task-template reference becomes unavailable.
- Use owning-service ports for initiative, document, property, and team data; never query their tables here.

## Checks

- Run `cargo check -p project_templates_core -p project_templates_outbound` against migrated local MacroDB or current SQLx metadata; this crate has no retained test files.
- Run `cargo fmt --all -- --check` and `just check`.
- Regenerate SQLx metadata and OpenAPI after contract/query changes.
- Measure changed queries and review migrations before committing.

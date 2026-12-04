# Project templates

## Scope

Project-template ownership, capture policy, replay-safe application, and primary
PostgreSQL persistence. Projects are initiatives, not Drive folders.

## Start here

- `src/domain.rs`: typed configurations, revision guards, and authorization through `entity_templates::policy`.
- `src/capture.rs`: view-authorized capture, open-task filtering, and calendar offset conversion.
- `src/application.rs`: immutable plans, stable entity identities, reference fallbacks, assignees, and partial recovery.
- `src/outbound.rs`: primary-backed template CRUD.
- `src/outbound/application.rs`: serialized application admission and monotonic progress; its separate, eight-connection guard pool cannot consume progress connections.
- `services/document_storage_service/src/service/project_templates.rs`: composition with owning initiative, documents, and properties services.

## Boundaries

- Reuse `entity_templates` for ownership, revisions, date arithmetic, property defaults, and the 120-Unicode-character `MAX_NAME_CHARACTERS` limit; depend on `task_templates` only for starter blueprints.
- Anchor both starter offsets to project start, or apply day if absent.
- Keep entity access and capture decisions in domain services; adapters return authorized facts.
- Admit an immutable application snapshot before entity creation and reuse its IDs on every retry.
- Cap starters at 100, page template lists by creation order in batches of 100, and retain inline fields when a task-template reference becomes unavailable.
- Use owning-service ports for initiative, document, property, and team data; never query their tables here.
- Capture selected status categories through the existing property snapshot; exclude completed-category starter tasks without checking a fixed option UUID.

## Checks

- Run `cargo check -p project_templates` against migrated local MacroDB or current SQLx metadata; this crate has no retained test files.
- Run `cargo fmt --all -- --check` and `just check`.
- Regenerate SQLx metadata and OpenAPI after contract/query changes.
- Measure changed queries and review migrations before committing.

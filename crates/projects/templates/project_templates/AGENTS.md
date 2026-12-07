# project_templates

Project-template ownership, capture, replay-safe application and primary
PostgreSQL persistence. Projects here are initiatives, not Drive folders.
Composition with the initiative, document and property services lives in
`services/document_storage_service/src/service/project_templates.rs`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Capture selected status categories through the existing property snapshot; exclude completed-category starter tasks without checking a fixed option UUID.

- Reuse `entity_templates` for ownership, revisions, date arithmetic,
  property defaults and the 120-character `MAX_NAME_CHARACTERS` limit;
  depend on `task_templates` only for starter blueprints.
- Use owning-service ports for initiative, document, property and team data;
  never query their tables here. Adapters return authorized facts; access
  and capture decisions stay in domain services.
- Admit an immutable application snapshot before creating entities and reuse
  its ids on every retry. Admission is serialized on a separate
  eight-connection guard pool so it can't starve progress writes.
- Anchor both starter offsets to project start, or the apply day if absent.
- Write whole days through `application::whole_day`: 00:00 UTC of the day when
  the applier has `enable-whole-day-dates` (decided once at admission, kept as
  `PreparedTask::calendar_days`), local midnight in the request's zone
  otherwise. Read dates with `DateValue::day_in` when applying and capturing.
  Legacy untagged defaults keep their instants.
- Cap starters at 100, page template lists by creation order in batches of
  100, and keep inline fields when a task-template reference disappears.

## Checks

- `cargo test -p project_templates_core -p project_templates_outbound` against migrated local MacroDB;
  `src/application/test.rs` covers date planning without a database.

# Entity templates

Shared policy and field/date primitives for templates that create tasks and
projects. CRUD, capture and persistence live in `crates/projects/templates/task_templates` and
`crates/projects/templates/project_templates`; document templates are a separate feature.

## Boundaries

- Stay independent of task/project services and database adapters.
- Hosts supply current membership facts for the owning team and select date
  anchors; this crate never reads a clock or time zone.
- `EntityTemplateConfiguration` keeps the `TaskTemplateConfiguration` OpenAPI
  identity; stored JSON and client contracts are unchanged.

## Checks

- No unit tests here: `just rust-check -p task_templates_core -p task_templates_outbound -p project_templates_core -p project_templates_outbound`
  against migrated local MacroDB or current SQLx metadata.

## Gotchas

- An absent date object preserves legacy absolute values; explicit null
  members clear dates.
- Resolve calendar days, not elapsed hours; project starters use project start
  for both offsets.

## Related

- [Task templates](../../../../docs/guides/task-templates.md),
  [project templates](../../../../docs/guides/project-templates.md)

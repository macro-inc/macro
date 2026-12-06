# Task templates

Personal and team task templates for the task composer: property definitions,
optional defaults, and creation-time field pins. `enable-task-templates` gates
only templates; ordinary task creation and pinning stay on.

## Start here

- `../templates/core/contents.ts` + `dates.ts`: fill-blank application,
  fixed/relative date rules, and default capture.
- `views/task-template-controls.tsx` (and `views/mobile/`, `views/shared/`):
  host picker wiring and dialog lifetimes.
- `primitives/template-controls.ts`: selection, permissions, and deletion.
- `../task-composer/primitives/template-workflow.ts`: the isolated editor and
  durable retry identities.

## Boundaries

- Authorization, persistence, and wire types live in `crates/projects/templates/task_templates`;
  use the generated API types. Team templates: creator and team admins edit;
  ownership is fixed after creation.
- Inject `TASK_TEMPLATE_CONTEXTUAL_PROPERTY_IDS` from the composer boundary so
  pure template helpers stay free of system IDs.

## Gotchas

- Unwrap reactive query defaults before decoding into cloneable drafts. `0`
  and `false` are populated; only empty strings and lists are blank.
- Persist editor state apart from the task draft (date rules, apply anchor,
  retry request in `templateEditor.request`). Exclude active submissions from
  recovery and keep the last applied baseline, so switching templates confirms
  dirty restored edits.
- Preserve unavailable field settings when editing, and contextual Source and
  launch presets across template replacement.
- Relative due dates follow start edits; a direct due edit becomes fixed for
  that draft. Never migrate legacy absolute date defaults implicitly.
- If the flag toggles, keep paused editor buffers and reject late saves. Close
  management dialogs on account, team, or selection changes.
- Wait for picker dismissal before mounting Edit or New; disable them while
  property definitions load.

## Checks

From `apps/web`:

- `bun run test src/features/task-templates src/features/task-composer`

Docs: `docs/guides/task-templates.md`.

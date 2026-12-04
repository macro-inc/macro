# Task templates

## What it is

Personal and team task templates for the task composer (property definitions,
optional default values/title/description/`shareWithTeam`, and creation-time
field pins), gated behind `enable-task-templates`.

## Start here

- `../templates/core/contents.ts` + `dates.ts`: shared fill-blank application,
  fixed/relative date rules, and default capture.
- `../templates/components/template-picker.tsx` + `template-name-strip.tsx`:
  shared desktop/touch picker and editor header controls.
- `views/task-template-controls.tsx` + `views/mobile/task-template-controls.tsx`
  + `views/shared/task-template-controls.tsx`: host picker wiring and dialog
  lifetimes.
- `primitives/template-controls.ts`: selection, permission checks, and deletion.
- `../task-composer/primitives/template-workflow.ts` +
  `views/task-template-editor-dialog.tsx` + `property-defaults.ts`: isolated
  template editor, durable retry identities, and composer pin defaults.

## Scope & boundaries

- Authorization, persistence, and wire types live in `crates/task_templates`
  (use generated API types). `enable-task-templates` is a web rollout gate —
  ordinary task creation and property pinning always remain enabled.
- Personal templates sync per owner; team templates belong to the team
  (creator + team admins edit/delete; ownership is immutable after creation).
- Inject `TASK_TEMPLATE_CONTEXTUAL_PROPERTY_IDS` from the composer boundary so
  pure template helpers stay free of system IDs.

## Gotchas

- **State & Solid cloning:** Unwrap reactive query defaults before decoding
  into cloneable draft values; replace immutable store snapshots with root
  patches. Treat `0` and `false` as populated values (only empty strings/lists
  are blank).
- **Draft & recovery isolation:** Persist template-editor state separately from
  the task draft (including date rules and apply anchor; keep retry request in
  `templateEditor.request`). Exclude active task submissions from recovery lists
  and persist the last applied baseline so switching templates confirms dirty
  restored edits. Preserve unavailable field settings when editing, and
  preserve contextual Source/launch presets across template replacement.
- **Dates & flag lifecycle:** Relative due dates recalculate on draft start
  edits; direct due edits become fixed for that draft only. Never implicitly
  migrate legacy absolute date defaults. Retain paused editor buffers if the
  flag toggles, reject late saves from disabled sessions, and close management
  dialogs on account/team/selection changes.
- **Dialog sequencing:** Wait for picker dismissal before mounting Edit/New
  dialogs; disable edit/create while property definitions are still loading.

## Checks

From `apps/web`:

- `bun run test src/features/task-templates src/features/task-composer`
- `bun run check` (and `just check` from repo root)

## Related

- `docs/guides/task-templates.md` · `crates/task_templates/AGENTS.md`

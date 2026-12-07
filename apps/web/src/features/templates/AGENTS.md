# Shared template UI

Reusable task and project template presentation and calendar-date rules.
Feature hosts own queries, authorization, persistence, editor lifetimes, and
template-kind labels.

## Start here

- `components/template-picker.tsx`: desktop choices and touch picker sheets.
- `components/template-ownership-toggle.tsx`: the only ownership control.
- `core/contents.ts` + `queries/configuration.ts`: blank-field application,
  field capture, wire and default conversion, unavailable-field retention.
- `core/dates.ts` + `primitives/date-defaults.ts`: calendar labels, whole-day
  offsets, live date rules, direct-edit detachment, and apply anchors.
- `template-date-editor.tsx` + `template-selector.tsx`: the device boundaries.
- `views/shared/template-discard.ts`: owner-bound discard confirmation.

## Gotchas

- Fixed and relative choices are equally available; null means no date.
- Start offsets resolve from the apply day and due offsets from the current
  start; both project-starter offsets resolve from the project start.
- Stored offsets are whole days, added as calendar days, never elapsed
  milliseconds, so daylight-saving changes can't shift them.
- Draft snapshots keep the apply anchor and active rules apart. Never restart
  the anchor on resume or mutate saved templates during draft edits.
- Legacy property dates stay fixed when no tagged date configuration exists.
- Template triggers don't depend on query data; loaded rows stay disabled until
  definitions are ready, and suspension stays inside menu content.
- Pagination props are optional so task templates stay unchanged.
- Date menus reuse `components/date-selector/`; don't restore a Current row,
  tabs, or a numeric Apply form. Custom date and Clear date stay pinned below
  the scrolling options.
- Touch selections stay tentative until Done; Cancel and an unchanged Done
  never rewrite legacy fixed timestamps.
- Confirm dirty dismissal from Close, Cancel, Escape, and outside interaction;
  pristine and completed saves never prompt.
- New templates use the footer ownership switch; existing ownership is locked,
  and created-entity sharing defaults are kept apart.

## Checks

From `apps/web`:

- `bun run test src/features/templates src/features/task-templates src/features/task-composer src/features/project-templates src/features/projects src/features/block-md/util/taskComposerStorage.test.ts`

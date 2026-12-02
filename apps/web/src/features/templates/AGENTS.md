# Shared template UI

## Scope

Reusable task and project template presentation and calendar-date rules. Feature hosts own queries, authorization, persistence, and isolated editor lifetimes.

## Start here

- `components/template-picker.tsx`: searchable desktop choices and touch picker sheets, extracted from task templates.
- `components/template-name-strip.tsx`: shared layout-icon tile, inline name input, and immutable team-sharing toggle; omit ownership menus and avatars.
- `core/dates.ts`: fixed calendar labels and whole-day offset arithmetic in the user's time zone.
- `core/contents.ts`: shared blank-field application and reusable field capture, extracted from task templates.
- `queries/configuration.ts`: shared wire/default conversion and retention of unavailable fields, extracted from task templates.
- `primitives/date-defaults.ts`: live date rules, direct-edit detachment, and recoverable apply anchors.
- `template-date-editor.tsx` and `template-selector.tsx`: sole device boundaries over desktop/mobile compositions.
- `views/shared/template-date-editor-body.tsx`: flat date-rule list shared by the property popover and filling touch sheet.
- `core/date-search.ts` and `primitives/date-search.ts`: shared date-search parser/preset adapters, calendar-rule suggestions, and localized rule labels.
- `components/template-date-pill.tsx`: relative rule plus calculated calendar date.

## Gotchas

- Keep fixed and relative choices equally available; null means no date.
- Resolve start offsets from apply day and due offsets from current start; resolve both project-starter offsets from project start.
- Use calendar-day arithmetic rather than adding elapsed milliseconds across daylight-saving changes.
- Preserve the apply anchor and active rules separately in task and template-editor draft snapshots; never restart the anchor on resume or mutate saved templates during draft edits.
- Keep legacy property dates fixed when no tagged date configuration exists.
- Keep template-kind labels in the feature host; shared picker defaults preserve task-template copy.
- Keep pagination props optional so task templates remain unchanged; load project pages near the scroll end or through Show more when filtered rows do not overflow.
- Reuse `components/date-selector/` for search, Current, calendar/clear actions, and keyboard navigation; do not restore fixed/relative tabs or a separate numeric Apply form.
- Keep stored offsets in whole days; display nonzero multiples of seven as weeks, and label negative offsets before the active anchor.
- Keep touch selections tentative until Done; Cancel and unchanged Done must not rewrite legacy fixed timestamps.

## Checks

- From `apps/web`: `bun run test src/features/templates src/features/task-templates src/features/task-composer src/features/project-templates src/features/projects src/features/block-md/util/taskComposerStorage.test.ts`.
- From `apps/web`: `bun run type-check`.
- From root: `just check`.
- Browser checks belong to the user.

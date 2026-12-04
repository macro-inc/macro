# Shared template UI

## Scope

Reusable task and project template presentation and calendar-date rules. Feature hosts own queries, authorization, persistence, and isolated editor lifetimes.

## Start here

- `components/template-picker.tsx`: searchable desktop choices and touch picker sheets, extracted from task templates.
- `components/template-name-strip.tsx`: bare neutral layout icon and wide 120-character name with a persistent neutral underline; omit header sharing, ownership menus, and avatars.
- `components/template-ownership-toggle.tsx`: the sole template ownership control, shared by task and project editor footers.
- `core/dates.ts`: fixed calendar labels and whole-day offset arithmetic in the user's time zone.
- `core/contents.ts`: shared blank-field application and reusable field capture, extracted from task templates.
- `queries/configuration.ts`: shared wire/default conversion and retention of unavailable fields, extracted from task templates.
- `primitives/date-defaults.ts`: live date rules, direct-edit detachment, and recoverable apply anchors.
- `template-date-editor.tsx` and `template-selector.tsx`: sole device boundaries over desktop/mobile compositions.
- `views/shared/template-date-editor-body.tsx`: flat date-rule list shared by the property popover and filling touch sheet.
- `core/date-search.ts` and `primitives/date-search.ts`: shared date-search parser/preset adapters, calendar-rule suggestions, and localized rule labels.
- `components/template-date-pill.tsx` and `components/template-date-pair.tsx`: value-only pills, plain-language start rules, Start + duration due rules, full tooltips, and adjacent nonwrapping triggers.
- `views/shared/template-discard.ts`: owner-bound confirmation shared by independent task and project template dialogs.
- `template-delete-action.tsx`: shared desktop Delete template / phone trash header action.

## Gotchas

- Keep fixed and relative choices equally available; null means no date.
- Resolve start offsets from apply day and due offsets from current start; resolve both project-starter offsets from project start.
- Use calendar-day arithmetic rather than adding elapsed milliseconds across daylight-saving changes.
- Preserve the apply anchor and active rules separately in task and template-editor draft snapshots; never restart the anchor on resume or mutate saved templates during draft edits.
- Keep legacy property dates fixed when no tagged date configuration exists.
- Keep template-kind labels in the feature host; shared picker defaults preserve task-template copy.
- Keep template triggers independent of query data; disable loaded rows until definitions are ready and contain any remaining suspension inside menu content.
- Keep pagination props optional so task templates remain unchanged; load project pages near the scroll end or through Show more when filtered rows do not overflow.
- Reuse `components/date-selector/` for search, checked current values, calendar/clear actions, and keyboard navigation; do not restore a Current row, tabs, or a numeric Apply form.
- Keep stored offsets in whole days; group relative options by their use-day/start anchor and fixed options separately, with muted resolved dates.
- Keep touch selections tentative until Done; Cancel and unchanged Done must not rewrite legacy fixed timestamps.
- Confirm dirty template dismissal from Close, Cancel, Escape, and outside interaction; keep pristine and completed saves prompt-free.
- Keep Custom date and Clear date pinned below the scrolling options; the date list never hides its actions behind scrolling.
- Align date-menu search glyphs with the option-row inset, reuse the canonical unpadded menu search input, and keep standard group-label spacing.
- Label date menus with their property name on desktop and phone; reuse `Property.Empty` for unset date pills.
- Use the footer ownership switch for new templates; lock existing ownership and preserve created-entity sharing defaults independently.

## Checks

- From `apps/web`: `bun run test src/features/templates src/features/task-templates src/features/task-composer src/features/project-templates src/features/projects src/features/block-md/util/taskComposerStorage.test.ts`.
- From `apps/web`: `bun run type-check`.
- From root: `just check`.
- Browser checks belong to the user.

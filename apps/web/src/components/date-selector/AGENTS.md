# Date selector list

## Scope

Source-agnostic date/rule choices shared by property dates and entity-template date editors. Callers own parsing, saved values, calendar content, and commit timing.

## Start here

- `date-selector.tsx`: typed options, search, current value, calendar and clear actions, focus, and keyboard navigation.
- `../../features/property/editors/selectors/PropertyDateSelector.tsx`: existing `useDateSearch` adapter and calendar.
- `../../features/templates/`: fixed/relative rule source and template popover/sheet hosts.

## Gotchas

- Keep feature types and date parsing out of the shared list.
- Mark the saved choice with `SingleSelectCheck`; prepend missing current choices only for the default, unfiltered list.
- Keep the keyboard cursor separate from the saved checkmark and expose it with `aria-activedescendant`.
- Preserve arrows, Ctrl+J/K, Enter, and empty Backspace/Delete clearing without closing.
- Keep Escape dismissing the editor in both list and calendar modes, matching the existing property picker.
- Keep keyboard events scoped to the active selector; do not consume another field's typing.
- Use `closeOnSelect={false}` for sheets that commit on Done, while retaining Escape cancellation.
- Use `fillHeight` for a sized sheet; keep the list's own scrolling.
- Keep Custom date and Clear date pinned outside the scrolling choices, while retaining their keyboard indices.
- Render source-supplied group labels for relative and fixed choices; keep parsing and rule semantics in callers.
- Keep the complete property-date suggestion list and its delayed focus in the property wrapper.

## Checks

- From `apps/web`: `bun run test src/components/date-selector src/features/templates src/features/property src/lib/core/util/dateSearch`.
- From `apps/web`: `bun run type-check`.
- From root: `just check`.
- Browser verification belongs to the user.

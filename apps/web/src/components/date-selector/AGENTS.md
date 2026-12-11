# Date selector list

Source-agnostic date and rule choices shared by property dates and template
date editors. Callers own parsing, saved values, calendar content, and commit
timing.

## Start here

- `date-selector.tsx`: options, search, current value, calendar and clear
  actions, and keyboard navigation.
- `../../features/property/editors/selectors/PropertyDateSelector.tsx`: the
  `useDateSearch` adapter and calendar.
- `../../features/templates/`: the fixed/relative rule source and template
  popover and sheet hosts.

## Gotchas

- Keep feature types and date parsing out of the shared list; render the
  source's group labels and leave rule semantics to callers.
- Mark the saved choice with `SingleSelectCheck`; prepend a missing current
  choice only for the default, unfiltered list.
- Keep the keyboard cursor separate from the saved checkmark and expose it with
  `aria-activedescendant`.
- Preserve arrows, Ctrl+J/K, Enter, and empty Backspace/Delete clearing without
  closing. Escape dismisses the editor in list and calendar modes alike.
- Scope keyboard events to the active selector; never consume another field's
  typing.
- Sheets that commit on Done use `closeOnSelect={false}` and keep Escape
  cancelling; a sized sheet uses `fillHeight` and keeps the list's scrolling.
- Pin Custom date and Clear date outside the scrolling choices, keeping their
  keyboard indices.
- The complete property-date suggestion list stays in the property wrapper.
- Callers focus the search through `inputRef` with `useSearchInputFocus`: a
  menu host takes focus as it mounts, so focusing on connect loses it.

## Checks

From `apps/web`:

- `bun run test src/components/date-selector src/features/templates src/features/property src/lib/core/util/dateSearch`

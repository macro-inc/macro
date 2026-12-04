# Calendar

Shared grids, Agenda, event composer, occurrences, and preferences. The route
is `../calendar-view/`; the legacy host is `../block-calendar/`.

## Start here

- `context/calendar-navigation-context.tsx` + `core/page-range.ts`: ranges and
  navigation; `hooks/use-calendar-occurrence-data.ts`: occurrence reads.
- `primitives/create-calendar-composer.ts` + `components/composer/parts/`: one
  composer model for desktop, agent and phone.

## Gotchas

- Reuse `lib/queries/calendar`, never a parallel event cache; mirror its export
  changes in `calendar-view/browser-test/preview-adapters.tsx`.
- Agenda stays on the navigation contract and phone Month on `MonthGrid`, never
  a (hidden) FullCalendar view.
- Carry event ID + occurrence key (a series ID is not one). Provider ends are
  exclusive, all-day form ends inclusive. Read clock times and custom repeat
  ends in `clockTimeZone` (never device zone); reject nonexistent DST times,
  keep RRULE fields across zone edits, and keep unknown availability unknown.
- The server stores the time zone on the event, not its occurrences:
  `mapCalendarOccurrence` gives an occurrence the series' zone. Details name it
  (Original time) only when it differs from the reader's and isn't UTC.
- Key what the open details mount on `selectedEventKey`, never the occurrence
  id: a move or a create's landing replaces the id, and a remount closes them.
- FullCalendar has no registered locale: pass its strings via `t` options. Read
  chip render props inside JSX, never in `EventContent`'s body, or every chip
  rebuilds on any event change.
- Pass `onPointerDownOutside={closeMenuWithoutCreatingEvent}` on every popover
  over the grid, so dismissing a menu never creates an event.
- Share one cache startup read across ranges (`CACHE_READ_DEADLINE_MS`) and
  reread cache updates from cache alone (`waitForCache`); never show another
  range's retained events during an initial load.
- Task due flags and `task-session:`/`task-logged:` blocks stay out of event
  selection, colors and chips; blocks write only via `createPlannedSessionWrites`.
- Banners go before the grid on every device (`CalendarGridColumn`): the phone
  bottom bar floats over the column's end.
- Seed async defaults only into untouched drafts. Calendar/Settings → Calendar use
  the interface language (`utils/time-format.ts`); untranslated hosts (`inEnglishWhen`/
  `InEnglish`), `formatDuration` (no `labels`), and `formatClockTime` (no locale, incl. `time-options.ts`) stay English.

- Project composer time edits separately from saved occurrences; preserve the mounted
  editor across periods and views, and remeasure the replacement chip before moving its anchor.
- Persist only explicit reusable call choices per user; existing events and explicit drafts
  win, while unsupported generated defaults fall back without rewriting the saved preference.
- Open Add guests directly with search focused; keep guest permissions in one checkmarked
  menu with the existing permission dependencies and inline phone choices.
- Keep desktop field rows at 12px vertical padding, with edge-to-edge hover and dividers
  only between fields; leave the title/footer borderless and the footer at 16px padding.
- Share `components/CalendarCallRow.tsx` between the composer and details: Copy while
  editing, Copy and Join while viewing, and inert host stubs until a link exists.
- Keep phone cards line-free and align two-line row icons with line one.
- Put floating composer/detail surfaces on portal-local Layer depth 3 with menu-surface;
  preserve flat pinned edges, native sheet glass, and the mobile inline Card frame.

## Checks

From `apps/web`:

- `bun run test src/features/calendar src/features/calendar-view src/components/date-time-range`
- `bunx playwright test --config src/features/calendar/browser-test/playwright.config.ts`
- `just test-calendar-details-browser` (repo root)

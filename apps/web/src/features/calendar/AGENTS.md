# Calendar

## What it is

Shared calendar grids, Agenda, event composer, occurrence projection, and
preferences. `../calendar-view/` owns the route/workspace; `../block-calendar/`
owns the legacy host.

## Start here

- `context/calendar-navigation-context.tsx` + `core/page-range.ts`: host-neutral
  date ranges and navigation.
- `components/CalendarPagerContext.tsx` + `components/CalendarPageRenderer.tsx`:
  virtual 7-slot pager (`SnapPager`) and per-slot FullCalendar reuse.
- `components/CalendarViewContext.tsx` + `hooks/use-calendar-occurrence-data.ts`:
  visibility, preferences, and account/range occurrence reads.
- `components/composer/parts/ComposerRoot.tsx` + `primitives/create-calendar-composer.ts`
  + `hooks/use-event-editor.ts`: shared desktop/agent/phone composer and saves.
- `primitives/create-calendar-panel-state.ts` + `create-calendar-panel-placement.ts`:
  exclusive sidebar/floating composer geometry.
- `primitives/create-agenda-paging.ts`: bounded Agenda windows and scroll anchors.
- `../../components/date-time-range/`: shared date/time arithmetic and clocks.

## Scope & boundaries

- Reuse `../../lib/queries/calendar/`; never add a parallel event cache.
- Keep Agenda on the navigation contract (never a FullCalendar view) and phone
  Month on `MonthGrid` (no hidden FullCalendar).
- Keep one composer model shared across normal and agent composers; keep the
  sidebar mini-calendar free of occurrence subscriptions.

## Gotchas

- **Event identity & time:** Always carry event ID + occurrence key (series ID
  alone is not an occurrence). Provider ends are exclusive; all-day form ends
  are inclusive. Zero-duration imported events are points, not editable ranges.
  Reject nonexistent DST times and preserve RRULE fields across time-zone edits;
  read another zone's calendar day via `Intl.DateTimeFormat` parts (under
  Playwright's `page.clock`, `TZDateMini.tz` reads the local day). Preserve
  unknown availability as unknown, never free.
- **FullCalendar traps:** Month weekday markers are UTC-based (format headers
  through FullCalendar's date environment). No FullCalendar locale is registered,
  so pass its UI strings via `t` options (changing function identity when
  messages load). Reuse each slot's FullCalendar within a view type and
  remeasure when host resizes without a window event. Read chip render props
  inside JSX/components, never in `EventContent`'s body (otherwise every chip
  rebuilds on any event change), and preserve unchanged objects via
  `keepUnchangedEvents`.
- **Outside clicks & popovers:** Pass `onPointerDownOutside={closeMenuWithoutCreatingEvent}`
  (`utils/open-event-outside-press.ts`) on every header/sidebar/search/nested
  popover so dismissing a menu does not create an event on the grid. Keep event
  popover `flip` limited to `left-start` and preserve `overlap` on guest/color
  pickers. Key calendar rows by calendar ID so color updates do not close pickers.
- **Cache reads:** Share one cache startup read across concurrent ranges
  (`CACHE_READ_DEADLINE_MS`), and reread cache updates from cache alone
  (`waitForCache`) without racing the server. Never show another range's
  retained events during initial account/range loads.
- **Task due flags & time blocks:** All-day `task-due:` items
  (`core/calendar-task.ts`) and timed `task-session:` / `task-logged:` blocks
  (`core/calendar-session.ts`) stay out of event selection/colors/chip registry;
  due flags sort after events (`EVENT_ORDER`) and read due days via `startDueOf`,
  while planned/logged blocks write only through `createPlannedSessionWrites`.
  `TaskSidebarList` holds a pressed row ticked until the open-task query drops
  it (unticking on `onRefused`) and hands `:focus-visible` focus to its
  neighbour or panel heading.
- **Desktop header & draft seeding:** Use `createLabelCollapse` (sizing title
  to the year's widest month); keep both Search faces mounted across measure.
  Seed async defaults only into untouched drafts and rebase initial state.
  Keep `preview-adapters.tsx` mirrored when changing `lib/queries/calendar`
  exports (otherwise details fixtures blank).

## Checks

From `apps/web` (or root for `just`):

- `bun run test src/features/calendar src/features/calendar-view src/components/date-time-range`
- `just test-calendar-details-browser` (from repo root)
- `bunx playwright test --config src/features/calendar/browser-test/playwright.config.ts`
- `bun run check`

## Related

- `docs/agent-guide/calendar.md` · `docs/design/calendar-scheduling-v1.md`

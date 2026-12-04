# Calendar

## Scope

Shared calendar rendering, event editing, preferences, and occurrence presentation.
`../calendar-view/` owns the route/workspace; `../block-calendar/` owns the legacy host.

## Start here

| Entry | Responsibility |
| --- | --- |
| `context/calendar-navigation-context.tsx` | Host-neutral dates, ranges, and navigation. |
| `components/CalendarPagerContext.tsx` | Live page/date metadata, shared clock/scroll, and bounded preloads. |
| `components/CalendarPageRenderer.tsx` | Real per-slot grids and date retargeting without remounts. |
| `../../components/ui/components/SnapPager/SnapPager.tsx` | Native virtual track, continuous recycling, and period commands. |
| `components/CalendarViewContext.tsx` | Selection, source visibility, and preferences. |
| `core/page-range.ts` | Exact date windows shared by grid rendering and adjacent preloads. |
| `hooks/use-calendar-occurrence-data.ts` | Account/range reads and event projection. |
| `components/composer/parts/ComposerRoot.tsx` | Composer context and shared parts. |
| `primitives/create-calendar-composer.ts` | Form permissions, metadata, and shared When model. |
| `primitives/create-calendar-composer-session.ts` | Mounted draft lifecycle and discard guard. |
| `primitives/create-calendar-panel-state.ts` | Exclusive sidebar card/editor occupancy. |
| `primitives/create-calendar-panel-placement.ts` | Floating/pinned geometry and drag telemetry. |
| `primitives/create-agenda-paging.ts` | Bounded Agenda windows and scroll anchors. |
| `../calendar-view/views/mobile/month-bars.tsx` | Phone Month rendering and day-sheet focus. |
| `../../components/date-time-range/DesktopCalendarTime.tsx` / `PhoneClockControls.tsx` | Shared event and availability clock controls. |
| `availability/time-settings.tsx` | The availability field desktop/phone composition boundary. |
| `components/composer/create-calendar-event-form-controller.ts` | Draft validation and field updates. |
| `hooks/use-event-editor.ts` | Save and conference-replacement transport. |

## Boundaries

- Keep pure logic in `core/`, reactive behavior in `primitives/`, presentation in `components/`, and host composition in `views/`.
- Reuse `../../lib/queries/calendar/`; never add a parallel event cache.
- Keep Agenda on the navigation contract, never a FullCalendar view.
- Keep Agenda route and in-window loading on shared ListSkeleton parts with the loaded heading and event-row geometry; keep empty days separate.
- Compose phone settings inline with existing sheet parts and composer phone-menu choices; keep the shared clock controls for every availability time field.
- Use semantic colors, shared type scales, and standard control props; group related content with container gap/padding.
- Keep the desktop header in one row; use createLabelCollapse on its controls, not ancestor widths or fixed pane breakpoints (its tighter spacing is a collapse step too), size the title to the year's widest month so paging never changes what collapses, shorten loaded and loading titles together, and keep Today labelled until the last fallback; preserve phone islands and place Tasks, then Booking links, below the sidebar mini calendar.
- Share date/time arithmetic and parsing through `../../components/date-time-range/`; pass clock preferences from hosts.
- Keep one composer model/context; share desktop fields and footer between the normal and agent composers while preserving agent review and phone composition.
- Retain main's unwired reference forms and Pager; remove superseded branch-only implementations.
- Let callers own `TraceFlow`; start interactions at actions and keep asynchronous work attached to its flow.

## Editing and placement

- Keep the same editor mounted while pinning or floating; guard dirty replacement and all dismissal paths.
- Capture pinned occurrence identity through split entry-state captors; retain pending restoration and invalidate only from authoritative in-range absence or explicit unpin.
- Seed values that arrive after a new event's composer opens (suggestions, the person's time zone) only into an untouched draft, re-basing its initial state so it stays clean.
- Use the shared sidebar target and drag primitive for cards and composers; gate pinning on measured host width without losing the requested pin.
- Constrain floating composers with the popover library's pane boundary, flip/shift, and collision padding; cap dimensions to the visible pane independently of viewport-sized library sizing.
- Put floating composers and event details on the shared menu-surface inside their portal's Layer depth 3; keep pinned surfaces flat, retain native sheet glass, and never replace the shared rim or elevation with outline/shadow overrides.
- Put the calendar grid's banners before the grid on every device (`CalendarGridColumn`): a phone's bottom bar floats over the end of the column.
- Preserve explicit metadata through both save and conference replacement; do not rewrite untouched values.
- Omit single-occurrence visibility, recurrence, and guest-policy writes without mutating the staged series draft.
- Compose phone menus as inline choices or pages inside the same sheet, never stacked drawers.
- Stage People and custom recurrence changes until Done; discard staged changes on Back or permission loss.
- Keep unsaved Day-grid resizing bound to the mounted draft, not persisted-event mutations.
- Project composer time edits separately from authoritative occurrences, preserve the editor through period/view changes, and remeasure its real chip before moving its anchor.
- Keep standalone composer hotkey scopes attached to their host so app shortcuts still run from text fields.
- Use the shared ToggleSwitch for All day and the same control surfaces for desktop and agent date/time fields.
- Keep the desktop composer header natural-height; use 12px field-section padding and edge-to-edge dividers only between field rows, with no title/footer divider; open the guest picker on the first Add guests press and preserve search focus.
- Keep guest permissions in one checkmarked menu, using inline phone choices and the existing permission dependency controller.
- Persist only explicit reusable conference choices per user; generated new-event defaults can opt in, while existing events and supplied draft choices stay authoritative.
- Keep call rows two-line and provider-branded, with in-place type choices, saved-link Copy while editing, and pre-save host stubs; keep Join on event-viewing surfaces; preserve phone grouped cards and align their two-line row icons with the first line.
- Cap desktop/agent descriptions with the shared Scroll area, leaving short content at natural height and phone description composition unchanged.
- Request recurring edit scope from the Save dropdown, including native form submission; preserve the supported `this_event`/`all` save path and single-occurrence restrictions.
- Keep eligible invitation forwarding as a labelled footer-leading action, separate from Save/Cancel and event-detail header icons.
- Keep native momentum on the virtual track; write during movement only to clamp touch overshoot to a mounted frame, and correct desktop fractional rests after quiet.
- Claim wheel paging only after accumulated horizontal intent crosses the direction-lock threshold; preserve the live vertical scroller for pending/vertical bursts and their momentum.
- Switch programmatic periods immediately with a 140ms small slide/fade, cancel rapid animations, and skip motion when reduced; preserve native gesture settlement.
- Navigate from known locator dates before loading occurrences, refine Agenda to the resolved occurrence day, and keep skeletons/errors inside the destination page.
- Disable wheel snapping during controlled alignment until the virtual destination rows are mounted.
- Keep all seven page frames laid out, recycle them during scrolling, follow the viewport centre, and prefetch three ranges ahead; never gate frames or assignment on data.
- Reuse each slot's FullCalendar for dates within one view, remount only at view-type changes, and never overlay another grid.
- Read an event chip's render props inside JSX or a component, never in the `EventContent` generator's own body: FullCalendar re-reports every chip on any change to its events, and a body read rebuilds every chip's DOM. Keep each unchanged event's object across answers (`keepUnchangedEvents`); an effect that must re-check on an answer tracks the state it checks (`isSyncing`), since an answer can leave the event list as it was.
- Remeasure interactive grids when their host resizes without a window event.
- Format FullCalendar headers through its date environment; Month weekday markers are UTC-based, not local dates, and all views share the Sunday-zero week-start preference.
- Pass FullCalendar's own words (the more link, its tooltip, the popover's close) through `t` as options: no FullCalendar locale is registered, so its defaults stay English, and a function option needs a new identity when the messages load (`countMessage`).
- Render phone Month directly with MonthGrid, with no hidden FullCalendar.
- Keep compact phone Month chip height and row pitch in the shared phone constants, and use the smallest existing event text token without shrinking day hit areas.
- Reserve the full two-row all-day envelope in phone Week; use 64px hours only in phone three-day view, leaving Day/Week spacing unchanged.
- Preserve continuous all-day span lanes unless overflow or the row limit requires compaction.
- Keep phone Month pills title-only and its day-sheet date noninteractive; use semantic readable text and full-strength calendar colors for event dots.
- Share one cache startup read across concurrent ranges, bounded by the read deadline (`CACHE_READ_DEADLINE_MS`); never restart it per reader. A viewport past that bound keeps the host's late answer (`not-ready`'s `later`) for when its server read fails.
- Reread a week for a change in the cache from the cache alone (`readCalendarViewport`'s `waitForCache`), never racing the server: a server answer leaves the cache behind the week, and the catch-up's commit starts the next reread.

## Checks

From `apps/web`, run affected tests and `bun run check`.
Run `bun run test src/features/calendar src/features/calendar-view src/components/date-time-range` for integrated changes.
From the repository root, run `just check`.
Use [the Calendar walkthrough](../../../../../docs/agent-guide/calendar.md) for signed-in desktop/phone verification.
Gallery examples supplement real-route checks; they do not replace them.

## Gotchas

- Preserve event ID plus occurrence key; a series ID alone is not an occurrence.
- Provider event ends are exclusive; all-day form end dates are inclusive.
- Imported zero-duration events are points, not editable ranges.
- Preserve authorization, protected guests, and read-only team projections through recomposition.
- Distinguish initial account/range loading from background refresh; never show another range's retained events.
- Keep the sidebar mini-calendar free of occurrence subscriptions; preserve today, selection, and visible-range markers.
- Key anything mounted for the open details on the selection (`selectedEventKey`, which only a new choice changes), never the occurrence id: a move or a create's landing replaces the id while the details follow it, and a remount closes what they have open.
- Nest desktop source rows with ViewSidebar.Branch; keep Team out of office inside Calendars, initially folded, and persist disclosures with the shared user-scoped sidebar storage.
- Filter cached team overlays by viewer/team member choices; use the shared people picker with stable open ordering and no upcoming area for zero choices.
- Keep sidebar booking links in a persisted, five-row section; reuse SchedulingHost and existing dialogs for in-place details, editing, and creation.
- Task due flags are all-day items whose ids start `task-due:` (`core/calendar-task.ts`): keep them out of event selection, colors and chip registration, sort them after events in a day's all-day row (`EVENT_ORDER` in `CalendarGrid.tsx`), keep `data-calendar-task-due` and `data-overdue` on the chip (the `+N more` flag, a due and an overdue one with their own labels, is CSS `:has` over FullCalendar's `visibility: hidden` harnesses in the day cell, and a container query on the day's bottom shortens the link to `+N` where the flag would not fit), read due days through `startDueOf` (never a calendar copy of the whole-day rule), and keep `data-calendar-task` on each task row's root so the row can become a drag source.
- Planned and logged time blocks are timed items whose ids start `task-session:` and `task-logged:` (`core/calendar-session.ts`): keep them out of event selection, colors and chip registration as due flags are, and plan, move and remove them only through time tracking's planned-session writes (`createPlannedSessionWrites`), never a calendar copy.
- The side panel's Tasks list (`components/tasks/TaskSidebarList.tsx`) ticks a pressed row until the open-task query drops it, since the cache re-evaluates the list about a second after the optimistic write, and unticks on `complete`'s `onRefused`. A row that leaves while holding keyboard focus (`:focus-visible`, so not after a mouse press) hands it to its neighbour's checkbox, or to the heading each side panel passes in.
- Give each menu or popover in the calendar page's header, sidebar and search `onPointerDownOutside={closeMenuWithoutCreatingEvent}` (`utils/open-event-outside-press.ts`): the press that dismisses it otherwise reaches FullCalendar and opens a new event. A Kobalte popover handles an outside press only while it is the top layer, so one nested in event details or the composer needs its own.
- Preserve unknown availability as unknown; never infer free status from unsupported or failed reads.
- Read the form's clock times, and write a custom rule's end date, in the composer's zone (the form's `clockTimeZone`), never the device's; reject nonexistent DST times in that zone and preserve RRULE fields when changing time zone.
- Word a series' repeat rule in the reader's zone wherever it sits beside dates in that zone (`eventRecurrenceDescription`), naming the event's zone only for a rule no wording says there. Read another zone's calendar day through `Intl.DateTimeFormat` parts: under Playwright's fixed clock (`page.clock`) `TZDateMini.tz` reads the local day.
- The server stores an event's time zone on the event, never on its occurrences: `mapCalendarOccurrence` gives an occurrence without one the series' zone, and event details name it (Original time) only when its clock differs from the reader's and it isn't UTC, which Outlook gives some meetings it imports from another calendar's invitation (one sent in New York time keeps New York).
- The calendar page's header, sidebar, phone menu, banners and prompts, event details, the teammate card, the Outlook Replace dialog, the composer (an agent's event draft and Command K's too), Copy availability, Settings → Calendar and the phone Calendar settings page, the grid's `+N more` task flags and a mentioned event's chip and hover card (their own words; the reference menu every item's card shares stays English) speak the interface language; the email invitation card and Settings → Email's calendar rows don't yet. A part both kinds render (the guest picker, the repeat choices, the RSVP scope dialog and its errors, reminder labels, `TurnOffCalendarDialog`, Add to calendar) takes an `english` option (`inEnglishWhen`), or an `InEnglish` variant, that the untranslated surface sets. The shared range fields' end time list writes its lengths (`formatDuration`) in English for a host that passes no `labels`: a database's date range cells and timeline, a date range property and a form's date question, which aren't translated yet.
- Mount scoped popover content only while open so focus attaches and restores correctly.
- Keep the agent tool's single proposed time and unsupported visibility read-only; do not invent alternatives.

---
pr: 605
title: "fix(calendar): keyboard focus in details and composer, forward field"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-view.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarCreateItems.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarCreateMenu.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarCreateMenu.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.test.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar-view/components/PhoneMonthEvent.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar-view/components/month/MonthDaySheet.tsx"
  - "apps/web/src/features/calendar-view/views/agenda/AgendaOccurrence.tsx"
  - "apps/web/src/features/calendar-view/views/agenda/AgendaWindowList.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerHost.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-bars.tsx"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.tsx"
  - "apps/web/src/features/calendar/components/agenda/AgendaEventRow.tsx"
  - "apps/web/src/features/calendar/components/composer/EventGuestsEditor.tsx"
  - "apps/web/src/features/calendar/core/composer-session.ts"
  - "apps/web/src/features/calendar/primitives/create-pinned-composer-selection.ts"
  - "apps/web/src/features/calendar/utils/composer-focus.test.ts"
  - "apps/web/src/features/calendar/utils/composer-focus.ts"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-10-pr605-keyboard-focus-in-details-and-composer-forward-field.md"
severity: user-facing
source: written
---

# fix(calendar): keyboard focus in details and composer, forward field

[#605](https://github.com/macro-inc/macro-internal/pull/605).

## Symptom

1. Pressing Enter or Space on an event chip on the calendar opened its details popover while leaving keyboard focus behind on the chip; the details' controls came ~170 Tab stops later after the sidebar and grid.
2. Opening the event composer from the calendar's New button and closing it with Escape left focus on the calendar pane instead of returning it to New, so the next Tab started from the top of the pane.
3. The Forward invitation recipient picker showed the placeholder "Add guests...", describing guest-list edits rather than forwarding.

## Root cause

1. `EventDetailsPopover` unconditionally called `event.preventDefault()` in `onOpenAutoFocus` to avoid stealing focus during inbox notification previews and deep links, without distinguishing keyboard activations on calendar events.
2. `CalendarCreateEventItem` called `openEventComposer()` with no `returnFocus`, so `CalendarComposerHost.open()` captured `document.activeElement` — the dropdown's `Event` menu item, which unmounted as soon as the menu closed. On Escape, Cancel, or Close, `CalendarComposerSurface` saw `target.isConnected === false` and fell back to `host.boundary()`.
3. `ForwardInvitationForm` reused `AddOnlyGuestsEditor` and `EventGuestPicker`, where `calendar.guestSearchPlaceholder` ("Add guests...") was hardcoded with no override prop.

## Fix

1. Added `isKeyboardActivation` and a monotonic `selectedEventFocusRequest` counter in `CalendarViewContext`, propagated from FullCalendar chips (`CalendarGrid`), Agenda rows (`AgendaEventRow`), and phone Month rows (`PhoneMonthEvent`). When opened or re-activated from the keyboard (floating or docked), `EventDetailsPopover` reads `focusRequest` inside `untrack()` in `onOpenAutoFocus` (so Kobalte's `createFocusScope` effect does not re-run and fire `onCloseAutoFocus` while open) and focuses its labelled `Popover.Content` dialog with `preventScroll: true` (keeping the first icon button's tooltip closed so the first Escape still dismisses the card), while mouse clicks and aims leave focus undisturbed; keyboard-opened `EventDetailsDrawer` captures the connected anchor before close and restores focus to it via `queueMicrotask`.
2. `CalendarCreateMenu` captures its `New` trigger button and provides a lazy `returnFocus` resolver to `CalendarCreateEventItem` (with a presentation lookup fallback if the sidebar unmounted while pinned). `SelectedEventDetails` similarly passes a lazy chip resolver on Edit, and `CalendarComposerSurface` resolves `returnFocus` via `resolveComposerReturnFocus` (skipping disconnected, disabled, or inert targets) when `!event.defaultPrevented`.
3. Added `calendar.forwardSearchPlaceholder` ("Forward to…") and an optional `placeholder` prop on `EventGuestPicker` / `AddOnlyGuestsEditor`, wired only to `ForwardInvitationForm`.

## How it was found

Keyboard walk of the calendar grid and Forward invitation flow on desktop.

## Prevention

- `composer-focus.test.ts` pins `isKeyboardActivation`, `resolveComposerReturnFocus`, and `findCalendarEventChip`.
- `CalendarViewContext.test.tsx` verifies `selectedEventFocusRequest` increments only on keyboard selects and is unaffected by mouse opens, refreshes, and reanchors.
- `SelectedEventDetails.test.tsx` covers keyboard open focus, Tab into details, re-activation, Escape/Close focus return, mouse no-steal, and Edit's redrawn-chip `returnFocus` resolver.
- `CalendarCreateMenu.test.tsx` verifies the `New` menu supplies its trigger button rather than the unmounting menu item.
- `EventGuests.test.tsx` verifies Forward invitation uses "Forward to…" while Add guests keeps "Add guests...".

## Prior art

- [#14774](https://github.com/macro-inc/macro/pull/14774) `postmortems/2026/2026-12-08-pr14774-return-focus-to-calendar-settings-menu-after-turn-off-confirmation.md`: a dialog opened from a calendar menu item lost focus on close because the item unmounted with the menu; returning focus to the menu's trigger fixed it.
- [#542](https://github.com/macro-inc/macro-internal/pull/542) `postmortems/2026/2026-12-10-pr542-return-focus-to-pipeline-actions-when-its-dialogs-close.md`: signal-opened dialogs from dropdown menu items need an explicit `returnFocus` target pointing at the trigger.
- [#13680](https://github.com/macro-inc/macro/pull/13680) `postmortems/2026/2026-12-04-pr13680-keep-the-keyboard-moving-through-the-event-composer.md`: kept keyboard navigation inside the desktop event composer without losing focus to the page.
- [#13785](https://github.com/macro-inc/macro/pull/13785) `postmortems/2026/2026-12-04-pr13785-translate-event-mention-times-reach-their-card-by-tab.md`: portaled event cards sit at the end of the DOM tab order and require explicit focus handoff on keyboard open.

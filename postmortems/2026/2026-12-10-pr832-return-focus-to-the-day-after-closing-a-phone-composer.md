---
pr: 832
title: "fix(calendar): return focus to the day after closing a phone composer"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/features/calendar-view/calendar-view.test.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar-view/components/month/MonthGrid.tsx"
  - "apps/web/src/features/calendar-view/components/use-open-event-composer.ts"
  - "apps/web/src/features/calendar-view/views/mobile/month-bars.tsx"
  - "apps/web/src/lib/core/util/createControlledOpenSignal.test.ts"
  - "apps/web/src/lib/core/util/createControlledOpenSignal.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-10-pr832-return-focus-to-the-day-after-closing-a-phone-composer.md"
severity: user-facing
source: written
---

# fix(calendar): return focus to the day after closing a phone composer

[#832](https://github.com/macro-inc/macro-internal/pull/832).

## Symptom

On a phone, closing the event composer opened from a Month day's Create event,
or from Edit in an event's details, left keyboard focus on the page instead of
the day or the event, so a keyboard or screen reader user had to find their
place again.

## Root cause

On a phone the composer opens as a popover split. The split manager's focus
lock returns focus to the element focused when the popover opened: here the
day sheet's Create event button, which the closing sheet unmounts, so focus fell
to the page. The composer request's `returnFocus`, which names where focus
belongs, reached only the desktop composer host; the phone path dropped it,
and the phone event details drawer's Edit passed none at all.
Even a saved reference to the day button would have gone stale: the phone
Month grid keyed its weeks and days by object, so it rebuilt every day button
whenever the visible events changed, as they do when the composer adds its
preview and again when the saved event arrives.

## Fix

`useFocusLock`'s release takes an optional return target, popover splits take
an opt-in `returnFocus` that feeds it, and the calendar composer opener
forwards its request's `returnFocus` on the phone path, the contract the
desktop host already keeps. Month's Create event, and an event opened from a
day's sheet, find the day button by date, and the Month grid keeps its day
buttons by position, so they and their focus survive event updates. The phone
details drawer's Edit passes the desktop
card's target (what opened the details, or the event's redrawn chip), so an
event edited from a day's sheet returns to the day. The Create menu's Event
item already passed one and now gets focus back on a phone too; a grid
selection returns to the grid, which the tap focused. Popovers that pass no
target behave as before.

## How it was found

Keyboard walk of the phone Month view on dev while verifying #756. Edit from
the phone details drawer turned up walking this PR's preview.

## Prevention

`createControlledOpenSignal.test.ts` checks that a lock released with a target
focuses it once the opener has gone, and still returns to the opener without
one. `calendar-view.test.tsx` checks that a Month day button and its focus
survive a change to the day's events. `SelectedEventDetails.test.tsx` runs
its Edit return-target check on the phone drawer as well as the desktop card.
Each new check failed before the fix.

## Prior art

- [#605](https://github.com/macro-inc/macro-internal/pull/605): the desktop New menu's composer returned focus to an unmounted menu item; a lazy `returnFocus` resolver fixed it for the desktop host only.
- [#756](https://github.com/macro-inc/macro-internal/pull/756): the phone Month day sheet's own focus restore undid the hand-over to the next surface; it now stays out of the way, which this fix relies on.
- [macro#14774](https://github.com/macro-inc/macro/pull/14774): a surface returning focus to the element captured at open fell to the page when that element unmounted; an explicit return target that wins over the captured one fixed it, phone included.
- [macro#13585](https://github.com/macro-inc/macro/pull/13585): the same focus lock fought a destination that had already taken focus; return-focus timing in this lock needs care.
- [macro#221](https://github.com/macro-inc/macro/pull/221): the lock snapshots `document.activeElement` at open, the captured opener this bug depended on.

---
pr: 8627
title: "fix(calendar): hide Edit on snapshot copies and drop refused detail edits"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.description.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.ts"
  - "apps/web/src/features/calendar/utils/event-interaction.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): hide Edit on snapshot copies and drop refused detail edits

[#8627](https://github.com/macro-inc/macro/pull/8627), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Rahul pressed Add to calendar on a channel-shared "Projects discussion" he is not on. His snapshot copy showed Edit in its details. Edit opened the full composer, which let him type into the description. Save was then refused with "Only the organizer can change this event.", and closing the composer asked him to discard changes. It was also unclear that the event was a copy.

Two things went wrong:

- A snapshot's `viewerCan` is empty: it has no RSVP, so the composer's lock rule (`rsvp && !editDetails`) did not apply. The composer opened unlocked even though the server refuses every detail change on a snapshot.
- When the lock arrived with the refusal, `LockedField` swapped its branch and remounted the description editor with the event's text. The form still held the typed text, so Save offered a change it could no longer send, and closing prompted to discard it. With a lock present from the start, the description editor already refused typing; only the lock arriving late let input in.

## Fix

Gab's coordinating session decided the behavior. Each part follows an existing precedent, named below.

- **A snapshot is not editable.** `canEditCalendarEvent` (`features/calendar/utils/event-interaction.ts`) excludes snapshots. The details popover and the phone drawer (`SelectedEventDetails.tsx`) show Edit only when it is true, and so does the Reschedule action in the everyone-declined notice. There is no Edit shortcut or context menu, and double-click only selects, so those were the only ways in. Grid drag and resize go through the same rule, so a snapshot can no longer be moved and then refused.
- **Delete stays, worded as deleting your copy.** The button and dialog say `Delete your copy`, and the dialog says the shared event stays as it is, instead of "Guests will be notified."
- **Locks follow the server's rule.** `guestEditsRestricted` now locks a snapshot as well as a guest without modify rights. This matches `require_detail_rights` in `calendar_events` (`is_snapshot || guest without modify`), so the composer locks exactly the fields the update would refuse. Guests without modify rights keep Edit, because their reminders and the add-only guests pill still work.
- **A refusal discards what it refused.** When the server answers `guests_cannot_modify`, `useEventEditor` calls a new `onDetailEditsRefused` callback. The composer then calls `resetDetails()` on the form controller, which returns title, time, repeat, location and description to the event's own values and keeps notification, guest and guest-permission changes. Save then offers nothing that would be refused, and closing no longer asks to discard edits that could never be saved.
- **The description shows the reset text.** The description editor reads its content only when it mounts, so it now remounts explicitly when its lock changes. Keeping the locked fields mounted instead (resolving `LockedField`'s children once) crashed the app in the browser with an `insertBefore` error, because the tooltip trigger would wrap nodes it then had to replace.
- I checked title, time, all-day, repeat, meeting link and location for the same gap. None of them took input while locked, but the Repeats pill still opened a list in which every option was disabled. Under the lock it is now disabled like time, location and meeting link. It stays read-only, opening its list, while an edit targets a single occurrence. The kind and calendar pills keep their existing read-only list on every edit.
- `docs/agent-guide/calendar.md` describes the snapshot actions and the reset after a refusal.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx`
- `apps/web/src/features/calendar/components/composer/EventForm.description.test.tsx`
- `apps/web/src/features/calendar/components/composer/EventForm.test.tsx`
- `apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts`
- `apps/web/src/features/calendar/hooks/use-event-editor.test.ts`
- `apps/web/src/features/calendar/types.test.ts`

## Prior art

_not recorded_

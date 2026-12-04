---
pr: 0
title: "fix(calendar): say plainly when a saved event was removed elsewhere"
date: 2026-12-04
area: "calendar"
paths:
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar/hooks/create-guest-invite-controller.ts"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "apps/web/src/features/calendar-view/components/EventGuests.test.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): say plainly when a saved event was removed elsewhere

[#0](https://github.com/macro-inc/macro/pull/0).

## Symptom

Saving an edit to an event, or one occurrence of a repeating event, that was
deleted or cancelled elsewhere showed "Failed to update event" with the
server's message under it: "the targeted occurrence was not found on the
recurring event; the calendar was out of date and has been refreshed". Moving
it on the grid and adding guests to it did the same.

## Root cause

The server refuses those writes with `not_found` or `occurrence_not_found`,
codes that mean the event is gone. The editor, the grid's drag handler and the
Add guests controller recognized only the guest-permission refusals and showed
every other refusal as a generic failure with the server's message as its
second line.

## Fix

`isCalendarEventGone` reads both codes from the REST and GraphQL errors, as
`isGuestEditRefused` reads its own, and the three surfaces then show one line,
"This event was deleted or cancelled.", the words the event's mention card
uses for the same state. The grid's generic failure is translated too.

## How it was found

Reproducing the occurrence lookup failure fixed in #13807 on dev: an edit of an
occurrence really removed at Google was refused as it should be, under a
message meant for logs.

## Prevention

`use-event-editor.test.ts` and `EventGuests.test.tsx` fail without the change:
they refuse a save with `occurrence_not_found` and expect the plain line alone.
`mutations.test.tsx` checks the predicate on both transports' errors.

## Prior art

- [#13464](https://github.com/macro-inc/macro/pull/13464): a delete refused with `not_found` or `occurrence_not_found` is read as done (`GONE_ERROR_CODES`); it left edit, move and invite refusals to their own messages, which this adds.
- [#13807](https://github.com/macro-inc/macro/pull/13807): `occurrence_not_found` also came from a lookup that missed an occurrence moved days away; after it, the code means the occurrence is really gone, which the new wording states.
- [#8557](https://github.com/macro-inc/macro/pull/8557): introduced the refusal-code predicates (`isGuestEditRefused`) this one follows.

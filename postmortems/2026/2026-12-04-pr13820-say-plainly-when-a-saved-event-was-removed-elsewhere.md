---
pr: 13820
title: "fix(calendar): say plainly when a saved event was removed elsewhere"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts"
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

[#13820](https://github.com/macro-inc/macro/pull/13820).

## Symptom

Saving an edit to an event, or one occurrence of a repeating event, that was
deleted or cancelled elsewhere showed "Failed to update event" with the
server's message under it: "the targeted occurrence was not found on the
recurring event; the calendar was out of date and has been refreshed". Moving
a removed event on the grid did the same, and adding guests to one showed
"Could not send invitations" over the server's message.

## Root cause

The server refuses those writes with `not_found` or `occurrence_not_found`:
the event, series or occurrence is no longer in the person's calendars (removed
at the provider, or its calendar or account gone from Macro). The editor, the
grid's drag handler and the Add guests controller recognized only the
guest-permission refusals and showed every other refusal as a generic failure
with the server's message as its second line.

## Fix

`isCalendarEventGone` reads both codes from the REST and GraphQL errors, as
`isGuestEditRefused` reads its own, and the three surfaces then show one line,
"This event was deleted or cancelled.", the words the event's mention card
uses for the same state. The client's own refusal of a write to an event whose
create has not landed ("still being created") also used `not_found`; it now
has a client code, `still_creating`, so it keeps its own message. The grid's
generic failure is translated too.

## How it was found

Reproducing the occurrence lookup failure fixed in #13807 on dev: an edit of an
occurrence really removed at Google was refused as it should be, under a
message meant for logs.

## Prevention

`use-event-editor.test.ts` (an edit) and `EventGuests.test.tsx` (an
invitation) fail without the change: they refuse the write with
`occurrence_not_found` and expect the plain line alone. `mutations.test.tsx`
checks the predicate on both transports' errors, and that an edit of an event
still being created is not read as gone.

## Prior art

- [#13464](https://github.com/macro-inc/macro/pull/13464): a delete refused with `not_found` or `occurrence_not_found` is read as done (`GONE_ERROR_CODES`); it left edit, move and invite refusals to their own messages, which this adds.
- [#13807](https://github.com/macro-inc/macro/pull/13807): `occurrence_not_found` also came from a lookup that missed an occurrence moved days away; after it, the code means the occurrence is really gone, which the new wording states.
- [#8557](https://github.com/macro-inc/macro/pull/8557): introduced the refusal-code predicates (`isGuestEditRefused`) this one follows.

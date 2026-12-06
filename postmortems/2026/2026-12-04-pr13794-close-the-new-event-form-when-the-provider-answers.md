---
pr: 13794
title: "fix(calendar): close the new event form when the provider answers"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/universal-input/actions.ts"
  - "apps/web/src/lib/queries/calendar/calendars.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-notices.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
  - "apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): close the new event form when the provider answers

[#13794](https://github.com/macro-inc/macro/pull/13794).

## Symptom

On dev, a new event created right after the calendar opened has three problems:

- Over REST, the form stayed open about 2 s after Create.
- A create made before the calendar list loaded showed no event until the provider answered and the week was read again (3 to 4 s).
- On the queued path, the form waited 1.1 to 1.6 s for the calendar list before it closed.
- A cache that stalled after answering once could leave the week empty, because the calendar list waited on it with no deadline.

## Root cause

- The create's `onSettled` returned `invalidateCalendarOccurrences()`. TanStack awaits `onSettled` before settling `mutateAsync`, so a REST create stayed open until the week's reread answered.
- Both create paths needed the calendar's record to build the local copy. The REST path built none without it. The queued path read it from the cache's calendar list (`targetCalendar`), which answers only after every read queued before it.
- `readCalendarList` read the cache alone, with no deadline, once the cache had answered a calendar read. `events()` is empty until the list arrives.

## Fix

- The create's reread runs on without holding the create (`refreshOccurrencesAfterWrite`, shared with `refreshAfterWrite`). A REST create settles when the provider answers, and the form closes then.
- At that moment, the local copy takes the provider's id on every week that shows it (`landShownEvent`). A delete or move made on it before the reread patches the event the server's copy arrives as.
- Both paths build the local copy from the calendar id the composer sends, without the calendar's record. The page colours it from the calendar list once the list names that calendar; the server's copy fills in the rest. `targetCalendar` and its list read are gone.
- A calendar list read with no list on screen gives the cache the one-second read deadline. After it, the list comes from whichever of the cache and REST answers first, as week reads do. A failed REST read waits on a cache that has answered before. A reread for a cache change still reads the cache alone. Span `calendar.read_list` records the source and the reason.
- The universal input hands the create its calendar record, so its local copy keeps the organizer and guest policy.
- Tradeoff: a queued create made before the composer had a list has no account id, which the cache engine's ranges need. Its copy shows only on the weeks open at the time until the server commits it.

## How it was found

- Dev measurements for the task timed creates after reloads. The REST form stayed open past the provider's answer. Creates made about 1 s after a reload showed their chip only at 3.0 and 3.8 s.
- Reading `readCalendarList` showed it had no deadline once the cache had answered.

## Prevention

- `tests/mutations.test.tsx` holds the week's reread. The REST create must settle, with its chip under the provider's id, before the reread answers. A delete of that chip must go to the provider's id.
- `tests/cache-fallback.test.tsx` lands a REST create and deletes it. A server read that brings the provider's copy back must keep it off the week.
- `graphql/tests/mutations.test.ts` never answers the list read. A queued create on a calendar the caller doesn't hold must still be accepted.
- `tests/cache-notices.test.tsx` holds the cache's list read after the cache has answered. The list must come from REST at the deadline, and a later cache change must read the cache alone. The cache's late answer must win over a slower REST read, and a failed REST read must wait for the cache rather than fail.

All but the land-then-delete test fail on main. That test needs `landShownEvent`, which main lacks. A review found the first list fallback dropped the cache's late answer; the race and its tests followed.

## Prior art

- [#12053](https://github.com/macro-inc/macro/pull/12053) (`2026-11-24-pr12053-close-the-event-dialog-once-the-save-is-queued.md`): the edit dialog awaited mutation settlement, including the occurrence refresh, after its write was visible. Its fix closes on the queued save. This PR does the same for the REST create.
- [#12100](https://github.com/macro-inc/macro/pull/12100) (`2026-11-25-pr12100-land-a-create-that-settled-while-the-cache-was.md`): edits made after a create settled stayed on the temporary id. This PR moves the REST local copy to the server id at the answer, for the same reason.
- [#13684](https://github.com/macro-inc/macro/pull/13684) (`2026-12-04-pr13684-keep-a-new-answer-to-an-invite-from-blinking-back-to-the-old-one.md`): a held patch must match what the server's copy arrives as. A patch keyed on the local id would not.
- [#11666](https://github.com/macro-inc/macro/pull/11666) (`2026-11-20-pr11666-read-the-week-from-rest-when-the-cache-cannot.md`) and [#12523](https://github.com/macro-inc/macro/pull/12523) (`2026-12-01-pr12523-one-not-ready-policy-for-soup-and-calendar-reads.md`): week reads give the cache a bounded head start, then read REST. The calendar list now follows the same read deadline.
- [#13492](https://github.com/macro-inc/macro/pull/13492) (`2026-12-04-pr13492-stop-rebuilding-every-event-chip-while-the-cache.md`): list and week rereads follow cache changes. A list reread still reads the cache alone, so changes add no REST reads.
- [#13777](https://github.com/macro-inc/macro/pull/13777) (`2026-12-04-pr13777-show-a-new-event-at-once-when-it-is-created-before-the-cache-answers.md`): gave the REST create its local copy, when the caller held the calendar. This PR drops that condition.

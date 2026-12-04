---
pr: 13777
title: "fix(calendar): show a new event at once when it is created before the cache answers"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): show a new event at once when it is created before the cache answers

[#13777](https://github.com/macro-inc/macro/pull/13777).

## Symptom

A new event created right after the calendar opened appeared on the week 1.6 to 2.5 s after Create on dev. Later creates showed at once.

## Root cause

Until the on-device cache answers its first read, `createCalendarEvent` sends a create over REST. That path had no local id for the new event. Nothing put it on the week, so its chip waited for the provider's answer and then for the refetch on settle. #13764 gave the queued path a local copy at once (`showCreatedOccurrence`, `holdShownEvent`) but left this path out.

## Fix

The REST path builds the same local copy as the queued create, with the builder extracted from `createThroughQueue`, under a local id that counts as being created. It shows the copy on the weeks that hold it and holds it over their reads, as the queued path does. When the provider answers, it lands the create under the provider's id and releases the hold, so the refetch puts the provider's copy in its place. On failure it drops the hold, which takes the copy off every week.

REST writes now address a local id the way queued writes do (`withServerEventId`): to the provider's id once the create has landed, refused before.

## How it was found

A dev measurement of #13764 timed creates made right after a reload. They went over REST, and their chips showed after the provider answered and the week was read again.

## Prevention

`tests/mutations.test.tsx` creates over REST with the provider's answer held. It checks four things:
- the local copy is on both weeks before the answer;
- the copy stays through the answer and is replaced by the provider's copy on the refetch;
- a refused create takes it off and leaves the composer to its caller;
- a delete of the local copy is refused before the answer and goes to the provider's id after.

All of these fail on main.

## Prior art

- [#13764](https://github.com/macro-inc/macro/pull/13764) (`2026-12-04-pr13764-show-a-new-event-on-the-week-as-soon-as-its-create-is-queued.md`): the queued create's local copy. It named this REST path as left out.
- [#13733](https://github.com/macro-inc/macro/pull/13733) (`2026-12-04-pr13733-keep-a-new-event-on-the-week-until-its-create-is-answered.md`): `holdShownEvent` matches the server's copy by id or by what the create sent, so a copy that arrives before its id is known never shows twice. This path reuses it.
- [#13573](https://github.com/macro-inc/macro/pull/13573) (`2026-12-04-pr13573-keep-a-deleted-event-off-the-week-while-the-delete-is-out.md`): held patches apply to every week answer until the write is answered; release on success, drop on failure.
- [#11717](https://github.com/macro-inc/macro/pull/11717) (`2026-11-21-pr11717-keep-a-just-created-event-visible-while-the.md`): after a REST create, an older cache answer could replace the week; the guards it added still cover the read after the hold is released.
- [#12098](https://github.com/macro-inc/macro/pull/12098) (`2026-11-25-pr12098-close-new-events-sooner-and-show-their-server-copy.md`): `landCreate` moves open details from the local copy to the server's. The REST path lands the same way, and its shared builder keeps the time zone off the local occurrence.

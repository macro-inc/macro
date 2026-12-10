---
pr: 776
title: "fix(calendar): keep refetched events when the desktop cache drops their write"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/network.ts"
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/range.test.ts"
  - "postmortems/2026/2026-12-10-pr776-keep-refetched-events-when-the-desktop-cache-drops-their-write.md"
severity: user-facing
source: written
---

# fix(calendar): keep refetched events when the desktop cache drops their write

[#776](https://github.com/macro-inc/macro-internal/pull/776).

## Symptom

After a web release that added an occurrence field, calendar views in the
desktop app showed only some of their events, sometimes for many reads in a
row. Web and phone clients on the same release showed every event.

## Root cause

The new field made every occurrence the older build had cached unreadable, so
each covered viewport refetched them once. In the desktop cache, a response's
write is refused when any foreground write begins while it waits, and each
viewport's coverage commit is such a write, so viewports refetching at once
superseded each other's page writes. The page fetch then rejected, and the
viewport answered with only the occurrences it could read, discarding the ones
the server had just returned.

## Fix

Page fetches reject with the page the cache did not take. The viewport refetch
retries such a page after a short jittered wait, and if the cache still does
not take it, answers with what it could read plus the server's copies of the
occurrences it could not; a later read retries the cache repair. The refetch
span records attempts, the failure reason and how many fetched occurrences it
answered with.

## How it was found

The production health check after the release: the refetch span failed for
desktop tabs only, and nearly all of them logged the superseded hydration.

## Prevention

`range.test.ts` covers a refetch whose page the cache refuses once (retried
and committed), one it keeps refusing (answered with the fetched occurrences
it could not read, keeping the cache's copy of the rest, then cached by a
later read), and one aborted between attempts.

## Prior art

- [#10806](https://github.com/macro-inc/macro/pull/10806) made the calendar
  backfill retry a window whose hydration a foreground write superseded; the
  viewport refetch had the same rejection and treated it as having no data.
- [#14916](https://github.com/macro-inc/macro/pull/14916): a native cache write
  that does not land must not quietly leave the calendar incomplete.
- [#557](https://github.com/macro-inc/macro-internal/pull/557) added the
  occurrence field whose rollout made cached occurrences unreadable and
  triggered the refetch.

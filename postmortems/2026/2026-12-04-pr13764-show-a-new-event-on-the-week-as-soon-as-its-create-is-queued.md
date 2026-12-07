---
pr: 13764
title: "fix(calendar): show a new event on the week as soon as its create is queued"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/keys.ts"
severity: user-facing
source: written
---

# fix(calendar): show a new event on the week as soon as its create is queued

[#13764](https://github.com/macro-inc/macro/pull/13764).

## Symptom

After pressing Create, a new event took from about half a second to several
seconds to appear on the week (once 15 s right after a page load), while
edits and deletes showed at once.

## Root cause

Edits and deletes patch the week's occurrence viewports directly
(`patchOccurrenceCaches`). A create through the cache's durable queue put its
local copy only into the cache engine, through its optimistic write. The week
saw it only after the viewport read the cache again, and both the write and
the reread wait behind other cache work. `holdShownEvent` kept the local copy
only on a week that already showed it, so it never put the event on a week.
On dev the request left the page 0.17 to 0.56 s after the click, and the chip
appeared another 0.2 to 0.6 s later.

## Fix

The queue's admission (`onAccepted`) now also hands over the local
occurrence. The create puts it on every viewport of the account it started
under, while that login is current, whose dates hold it
(`showCreatedOccurrence`), then the existing hold keeps it through rereads
that don't have it yet. Showing it at admission rather than at the click
keeps any edit of the new event queued behind its create. The create span
records `calendar.create.shown_viewports`.

## How it was found

Measured on dev during a verification walk of the previous create fix, by
timing the chip against the request in the page.

## Prevention

`tests/cache-fallback.test.tsx` shows a new event on a week before the cache
has it, keeps it through a reread that lacks it and takes it off when the
create is refused; it goes only on the signed-in account's weeks whose dates
hold it (timed and all-day edges), once, and nowhere once another account
signed in after the create started. `graphql/tests/mutations.test.ts` checks that
admission hands over the local occurrence.

## Prior art

- [#13733](https://github.com/macro-inc/macro/pull/13733) added `holdShownEvent`, which keeps a new event on a week that shows it but never puts it on one.
- [#13573](https://github.com/macro-inc/macro/pull/13573) patched the week directly for deletes and held the patch over rereads; creates did not get the direct patch.
- [#12098](https://github.com/macro-inc/macro/pull/12098) took the calendar list read out of the create path; this change adds no read before the queue either.
- [#12100](https://github.com/macro-inc/macro/pull/12100) kept creates that settle while the cache is paused pending; the shown copy follows the same create tracking.
- [#11717](https://github.com/macro-inc/macro/pull/11717) kept a just-created event from being replaced by an older cached range.

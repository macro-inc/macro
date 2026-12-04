---
pr: 13573
title: "fix(calendar): keep a deleted event off the week while the delete is out"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-notices.test.tsx"
severity: user-facing
source: written
---

# fix(calendar): keep a deleted event off the week while the delete is out

[#13573](https://github.com/macro-inc/macro/pull/13573).

## Symptom

With calendar reads on the local cache, a deleted event left the week at once, came back for about a second, then left for good.

## Root cause

The delete patches the week's TanStack queries at once (about 0.3 s after the click), but its own cache lookups queue behind viewport reads, so the delete reached the cache 0.7 to 1.2 s later. A viewport reread that a cache change started in that window answered without the delete and replaced the patched week until the server answered. Edits and invites patch the week through the same step and had the same gap.

## Fix

`patchOccurrenceCaches` now holds each write's patch (`holdOccurrencePatch` in `occurrences.ts`) and every viewport answer applies the held patches before it reaches the query. A settled write releases its patch, which still applies to answers for reads that started before the release; a failed write drops it, so a refused delete brings the event back. A queued delete holds its patch until the server answers it (released on committed, gone or unknown, dropped on refused); queued edits and invites still release theirs when they are queued. Held patches apply only within the sign-in that made them. Patches are idempotent when applied again: a delete latches the calendar copy it removes, and an edit the copy it changes.

## How it was found

Reported on dev. Tracing the tab's GraphQL requests and logpoints on the cache reads showed the patch landing, a notice-triggered reread answering without the delete, and the delete reaching the cache after it.

## Prevention

`cache-notices.test.tsx` deletes an event while a cache change rereads the week and checks it stays off the week from the click on without waking readers, comes back when the delete fails or the server refuses a queued delete, stays off until a queued delete is answered, keeps the event under its other calendar when one copy is deleted, keeps an edit on the copy it was made to, and stops holding once someone signs in again. Each fails without its part of the fix.

## Prior art

- [#8786](https://github.com/macro-inc/macro/pull/8786): calendar writes settle at the provider result and refresh in the background, because viewport reads queue behind local cache work; the held patch is released when the write settles, not when that refresh lands.
- [#11958](https://github.com/macro-inc/macro/pull/11958): a change notice rereads viewports independently of the delta; that reread is the one that overwrote the patch.
- [#5534](https://github.com/macro-inc/macro/pull/5534): RSVP rolls back only occurrences its write still owns; RSVP's own patch is left as it is here.

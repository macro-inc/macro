---
pr: 13684
title: "fix(calendar): keep a new answer to an invite from blinking back to the old one"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-notices.test.tsx"
severity: user-facing
source: written
---

# fix(calendar): keep a new answer to an invite from blinking back to the old one

[#13684](https://github.com/macro-inc/macro/pull/13684).

## Symptom

With calendar reads on the local cache, pressing Yes, Maybe or No on an event's "Going?" sometimes highlighted the previous answer again for about a quarter second before settling on the new one. Week chips look the same for any answer, so only the open details showed it.

## Root cause

The answer patches the week's TanStack queries at once, but its own cache lookups queue behind viewport reads, so it reaches the cache later. A viewport reread that a cache change started in that window answered with the old response and replaced the patched week. #13573 closed the same gap for deletes and edits with held patches and left the RSVP patch out.

## Fix

The RSVP mutation holds its patch (`holdOccurrencePatch`) from the press until the answer settles, and drops it when the answer fails. Because answer buttons stay live while an answer is out, answers can overlap. The answers still out are kept in order. A held answer gives way to any newer answer for the same occurrence and attendee, settled or not, so an older answer never shows over a newer one. A failed answer leaves the list, so the answer it replaced shows again. The list empties once every answer has settled. The hold matches occurrences by the answer's scope, not by what was cached at the press, so a series answer also covers occurrences a viewport loads while it is out.

## How it was found

Reported on dev while verifying #13573: about one answer in ten blinked, on desktop and on a phone.

## Prevention

`cache-notices.test.tsx` answers an invite while a cache change rereads the week. It checks that the new answer shows from the press on, and that a failed answer brings the old one back. It also checks overlapping answers: a newer answer stays over an older one still out, and an older answer stays when every newer one fails. Finally, it checks that a series answer covers an occurrence the week gains while the answer is out. Removing the hold, the newest-answer check, the removal of failed answers or the drop each fails at least one of them.

## Prior art

- [#13573](https://github.com/macro-inc/macro/pull/13573) `postmortems/2026/2026-12-04-pr13573-keep-a-deleted-event-off-the-week-while-the-delete-is-out.md`: the same reread gap for deletes and edits, and the held patches this reuses.
- [#5534](https://github.com/macro-inc/macro/pull/5534) `postmortems/2026/2026-08-10-pr5534-keep-rsvp-buttons-live-during-the-provider-round.md`: answers stay live during the provider round trip, so overlapping answers are normal and a failed one rolls back only what it still owns; the hold keeps that rule.

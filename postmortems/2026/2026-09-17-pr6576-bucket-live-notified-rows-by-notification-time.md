---
pr: 6576
title: "fix(inbox): bucket live-notified rows by notification time when the server sort is off"
date: 2026-09-17
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/inbox-view/queries/inbox-query.ts"
  - "apps/web/src/features/inbox-view/queries/inbox-results.test.ts"
  - "apps/web/src/features/inbox-view/queries/inbox-results.ts"
severity: user-facing
source: backfilled
---

# fix(inbox): bucket live-notified rows by notification time when the server sort is off

[#6576](https://github.com/macro-inc/macro/pull/6576), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A freshly-notified row in the new Home layout shows up in an old date section ("Earlier this month") instead of "Last few minutes". The Signal/Noise buckets read a row's `notifiedAt` only when `capabilities.notifiedSort` is on, but that flag gates the *server* `notified_at` candidate query (kept off because it plans quadratically) — coupling the free client-side bucketing to it meant that with the flag off a fresh comment on a stale entity fell back to content recency and sank into the wrong section until a refetch caught up.

This splits the two concerns: the server `sort_method` stays gated behind `notifiedSort`, while `inboxGroupTimestamp` now buckets any notification-feed row on its `notifiedAt` whenever the stamp is present. A live websocket notification stamps that value synchronously through the notified floor (`bumpSoupEntityNotifiedAt`), so the row re-buckets into "Last few minutes" immediately rather than after the next refetch. Rows with no stamp, and the non-notification tabs, are unchanged and still bucket by content recency.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/inbox-view/queries/inbox-results.test.ts`

## Prior art

_not recorded_

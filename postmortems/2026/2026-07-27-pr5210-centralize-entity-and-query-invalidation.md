---
pr: 5210
title: "fix(notifications): centralize entity and query invalidation/refetching"
date: 2026-07-27
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/notifications/index.ts"
  - "apps/web/src/features/notifications/use-notification-updates.ts"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: enriched
---

# fix(notifications): centralize entity and query invalidation/refetching

[#5210](https://github.com/macro-inc/macro/pull/5210), merged 2026-07-27.

## Symptom

_not recorded_

## Root cause

Notification-driven query refreshes were registered inside `SoupView`, tying them to that view's lifecycle.

## Fix

`use-notification-updates.ts` routes known gateway notification types to cache refreshes. `routes/Root.tsx` registers the handler on the global notification source and the Soup view drops its local invalidation callbacks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4821](https://github.com/macro-inc/macro/pull/4821): handled another notification transport lifecycle case by invalidating queries on reconnect.

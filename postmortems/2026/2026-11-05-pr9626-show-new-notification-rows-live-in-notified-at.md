---
pr: 9626
title: "fix(home): show new notification rows live in notified_at lists"
date: 2026-11-05
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/notification/notification-soup.ts"
  - "apps/web/src/lib/queries/notification/tests/user-notifications.test.tsx"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: backfilled
---

# fix(home): show new notification rows live in notified_at lists

[#9626](https://github.com/macro-inc/macro/pull/9626), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

The phone's Notifications screen (Home's Signal list on touch devices) never showed a new notification's row until its next read, such as switching tabs and back. Rows already in the list updated in about 0.3s, so only conversations new to the list were affected.

Home's desktop Signal reads the server work feed and was not affected.

## Fix

`refetchSoupEntity` returns early on a cache miss when GraphQL Soup is on, on the reasoning that GraphQL lists never read this cache, so a miss means no REST list shows the entity. That guard stopped list refresh storms, but `notified_at` lists are served by REST, so a notification for a row they don't have yet was dropped.

```
new notification, entity not cached
  a notified_at list is on screen -> fetch the row and insert it
  otherwise                       -> fetch nothing, as before
any other change, entity not cached -> fetch nothing, as before
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/notification/tests/user-notifications.test.tsx`
- `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts`

## Prior art

_not recorded_

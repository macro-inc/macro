---
pr: 9041
title: "fix(soup-cache): read notification targetEntityType so backfill pages complete"
date: 2026-10-28
area: "soup-cache"
crates:
  - "soup_filter_cache_adapter"
paths:
  - "crates/soup_filter_cache_adapter/src/notifications.rs"
  - "crates/soup_filter_cache_adapter/src/notifications/test.rs"
  - "crates/soup_filter_cache_adapter/src/notifications/test/target_type.rs"
severity: user-facing
source: backfilled
---

# fix(soup-cache): read notification targetEntityType so backfill pages complete

[#9041](https://github.com/macro-inc/macro/pull/9041), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

#8536 changed `SoupNotificationStateFields` to select `entityType: targetEntityType`. The Soup cache adapter stores selected fields by schema name, not response alias, so cached notifications carry `targetEntityType` and no `entityType`. The adapter read only `entityType`:

- `snapshot_facts` failed on every notification, so the parent projection was marked incomplete and `authoritative_projection_mutations` rejected the whole page with "SoupBackfill page contains an incomplete required cache projection". The page is never checkpointed, so clients refetch it indefinitely.
- `association` found no parent for cached notifications, so marking a notification seen or done stopped updating the parent's notification state locally.

Since the web build that shipped #8536 this error runs at roughly 1,100 per hour in production. Watch it in Datadog with:

```
service:web-app env:prod "incomplete required cache projection"
```

## Fix

Both readers now take `targetEntityType` first and fall back to the deprecated `entityType`. `targetEntityType` is canonical: `entityType` maps types outside Soup (external chats) to `DOCUMENT`, so preferring it keeps those notifications from counting toward a document. For the partitions the adapter projects (`DOCUMENT`, `PROJECT`, `CHAT`, `CHANNEL`, `DATABASE_ROW`) both enums use the same values. The fallback covers older web bundles and records already cached with `entityType`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 3949
title: "fix(email): pasted email mentions no longer show as deleted after a new-email notification"
date: 2026-06-10
area: "email"
crates: []
paths:
  - "js/app/packages/notifications/notification-resolvers.ts"
  - "js/app/packages/notifications/tests/notification-resolvers.test.ts"
  - "js/app/packages/queries/preview/dataloader.ts"
  - "js/app/packages/queries/preview/tests/dataloader.test.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: enriched
---

# fix(email): pasted email mentions no longer show as deleted after a new-email notification

[#3949](https://github.com/macro-inc/macro/pull/3949), merged 2026-06-10.

## Symptom

Pasting a valid email link into an editor could render the mention as Deleted.

## Root cause

The notification resolver cast `email_thread` to an item type with no fetcher. `PreviewDataLoader` then cached the missing result as `does_not_exist` under the shared ID.

## Fix

Map `email_thread` to the supported email preview type and skip types without a route in `notification-resolvers.ts`. In `queries/preview/dataloader.ts`, return `no_access` for missing batch entries and preserve explicit deletion results from fetchers.

## How it was found

_not recorded_

## Prevention

`notifications/tests/notification-resolvers.test.ts` covers email mapping and unsupported types. `queries/preview/tests/dataloader.test.ts` covers missing results and explicit deletion.

## Prior art

None found.

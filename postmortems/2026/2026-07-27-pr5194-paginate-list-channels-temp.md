---
pr: 5194
title: "fix(channels): paginate list channels (temp)"
date: 2026-07-27
area: "channels"
crates:
  - "channels"
  - "web"
paths:
  - "apps/web/src/lib/queries/channel/channels.ts"
  - "apps/web/src/lib/queries/channel/tests/channels.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/channel-list-types.ts"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "crates/channels/src/domain/models.rs"
  - "crates/channels/src/inbound/list_router.rs"
  - "crates/channels/src/inbound/list_router/test.rs"
severity: user-facing
source: backfilled
---

# fix(channels): paginate list channels (temp)

[#5194](https://github.com/macro-inc/macro/pull/5194), merged 2026-07-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

temporary fix to paginate the list channels endpoint past 100, this should be replaced by using existing gql entities endpoint when available.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/channel/tests/channels.test.ts`

## Prior art

_not recorded_

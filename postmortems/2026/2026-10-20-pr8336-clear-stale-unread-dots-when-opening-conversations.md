---
pr: 8336
title: "fix(channels): clear stale unread dots when opening conversations"
date: 2026-10-20
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/notification-projection-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/notification-projection.browser.e2e.ts"
  - "apps/web/src/lib/queries/channel/detail.test.ts"
  - "apps/web/src/lib/queries/channel/unread-cache.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/channel-detail.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): clear stale unread dots when opening conversations

[#8336](https://github.com/macro-inc/macro/pull/8336), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

A DM read on another device can keep its blue unread dot on web after opening if the live read update was missed. Opening fetches an empty unread list, so no mark-read mutation runs to repair the sidebar's separately cached unread relationship. A page reload clears it.

## Fix

- Refresh the sidebar's bounded unread relationship in the existing conversation-detail request, including empty results. A separate response alias preserves the complete notification source used for read marking.
- Add a browser regression using the production cache worker and WASM: opening a remotely read conversation clears its stale unread relationship while preserving another conversation's unread notification.
- Document the cross-device regression check. [Before/after browser-fixture proof](https://gab-dev.tail90e751.ts.net/dm-unread-fix/) uses synthetic data and the original/current generated queries.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/worker/browser-test/notification-projection-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/notification-projection.browser.e2e.ts`
- `apps/web/src/lib/queries/channel/detail.test.ts`
- `apps/web/src/lib/queries/channel/unread-cache.test.ts`

## Prior art

_not recorded_

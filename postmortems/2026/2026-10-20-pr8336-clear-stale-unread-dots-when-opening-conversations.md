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
source: enriched
---

# fix(channels): clear stale unread dots when opening conversations

[#8336](https://github.com/macro-inc/macro/pull/8336), merged 2026-10-20.

## Symptom

A DM read on another device could keep a blue unread dot after being opened on web.

## Root cause

When the detail query returned no unread notifications, no mark-read mutation ran. The sidebar's separately cached bounded relationship stayed stale.

## Fix

`channel-detail.graphql` refreshes the sidebar relationship under its own alias while retaining the full detail notification source. An empty result now clears the sidebar dot.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/graphql-cache/worker/browser-test/notification-projection.browser.e2e.ts` checks stale unread cleanup with the production cache worker and preservation of another conversation's unread dot.

## Prior art

None found.

---
pr: 11498
title: "fix(channels): render cached chat navigation without phantom favorites"
date: 2026-11-19
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/AGENTS.md"
  - "apps/web/src/features/channels-view/CLAUDE.md"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/mobile/MobileSectionsView.tsx"
  - "apps/web/src/features/channels-view/queries.test.ts"
  - "apps/web/src/features/channels-view/queries.ts"
  - "apps/web/src/features/channels-view/queries/channel-list-search-pool.ts"
  - "apps/web/src/features/crm/queries/activity.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/lib/queries/channel/by-ids.ts"
  - "apps/web/src/lib/queries/channel/list-entity.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-items.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/items.transport-refetch.test.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): render cached chat navigation without phantom favorites

[#11498](https://github.com/macro-inc/macro/pull/11498), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Chat's bounded Soup lists did not reuse the already-persisted, account-scoped channel list. A normalized-cache miss therefore made reopening or reloading wait for another request. Favorites also displayed extra skeletons for metadata enrichment that could yield no additional visible rows.

A non-browser Solid source harness ran five trials per case with six cached channels and real local GraphQL requests:

| First source rows, median | Before | After |
| --- | ---: | ---: |
| Cold, no cache | 35.30 ms | 32.01 ms |
| Warm shared cache | 32.13 ms | 0.32 ms |
| Reload snapshot restore | 31.48 ms | 0.69 ms |

These are source-readiness timings, not browser paint measurements. The harness controls the normalized-cache miss and models asynchronous snapshot restoration; it does not measure IndexedDB startup. Background HTTP still takes about 31–32 ms. The cold-load difference is measurement noise, not a backend speedup.

## Fix

The existing viewer-scoped channel list seeds each bounded sidebar section while Soup loads. Partial local records enrich that seed. Only a cached or fetched page for the current input replaces its membership, including an empty page; previous-input placeholders and an empty offline index do not qualify.

Favorites render their existing metadata without promising additional skeleton rows. Reference queries skip already-loaded channels, retain retry feedback on failure, and hide a missing favorite only after a page confirms its absence. Saved favorites are not deleted.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/channels-view/queries.test.ts`
- `apps/web/src/features/crm/queries/activity.test.ts`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`
- `apps/web/src/features/home/queries/use-home-query.test.ts`
- `apps/web/src/lib/queries/soup/graphql/items.test.ts`
- `apps/web/src/lib/queries/soup/items.transport-refetch.test.ts`

## Prior art

_not recorded_

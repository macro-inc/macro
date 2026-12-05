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
source: enriched
---

# fix(channels): render cached chat navigation without phantom favorites

[#11498](https://github.com/macro-inc/macro/pull/11498), merged 2026-11-19.

## Symptom

Chat could wait for a new request on reopen even with channels cached. Favorites could show skeletons for rows that did not exist.

## Root cause

Bounded Soup lists did not reuse the account-scoped channel projection, and Favorites treated pending metadata references as pending rows.

## Fix

The Chat view reuses a cached channel pool across lists, search, and mobile pins. It preserves cached rows until authoritative page evidence arrives and stops rendering speculative Favorites skeletons.

## How it was found

A local source harness measured cached rows arriving later before the change.

## Prevention

`apps/web/src/features/channels-view/queries.test.ts` and `components/rail/ChannelsRail.test.tsx` cover initial cache hydration, page evidence, and reference loading.

## Prior art

None found.

---
pr: 10616
title: "fix(channels): recover bounded mobile section loading"
date: 2026-11-14
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/mobile/MobileSectionsView.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/mobile/mobile-section-tabs.ts"
  - "apps/web/src/features/channels-view/queries.test.ts"
  - "apps/web/src/lib/queries/channel/by-ids.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-predicate-query.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-predicate-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): recover bounded mobile section loading

[#10616](https://github.com/macro-inc/macro/pull/10616), merged 2026-11-14.

## Symptom

Selecting a large channel section on mobile could block the UI. A stale cache predicate could also leave records indefinitely unhydrated.

## Root cause

Section selection scanned a membership array for every conversation, and old predicate revisions could keep the query waiting forever.

## Fix

The mobile section logic uses indexed membership and retains available rows during hydration. Cache predicates report an error after repeated stale reads so missing-record hydration can proceed.

## How it was found

A headless Solid reproduction measured a 41-second membership scan on a large section.

## Prevention

`apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx` and `apps/web/src/lib/queries/soup/graphql/create-predicate-query.test.ts` cover loading and stale predicates.

## Prior art

None found.

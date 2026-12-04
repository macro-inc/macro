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
source: backfilled
---

# fix(channels): recover bounded mobile section loading

[#10616](https://github.com/macro-inc/macro/pull/10616), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

Mobile section selection repeatedly scans a reactive membership array for every conversation. With 20,000 channels and 10,000 matching IDs, a single pre-fix scan took 41 seconds synchronously in a headless Solid runtime, blocking the UI thread. The indexed scan took 14 ms on the same machine. Literal name matching over those 20,000 channels took about 13 ms; the expensive operation is membership filtering after matching.

Separately, a cache predicate that keeps returning an older revision can prevent missing-record hydration from starting. These paths have deterministic regressions. The reported native app-wide spinner has not been reproduced on a device, so this PR does not claim to establish the complete native incident's root cause.

The GraphQL scale probe also exposed repeated compilation of unchanged 500-ID filters. Memoizing each batch's arguments reduced completion of 10,000-member hydration from about 15 seconds to 4.2 seconds in the same headless composition. The probe uses fake transport/cache boundaries; these timings do not measure native IPC or production network latency.

## Fix

Index mobile membership once and share the filtered result. Keep the existing cache-first lookup: show resolved rows, hydrate only missing identities, and let later cache changes update membership. Stop an uninterrupted stale-read loop after three attempts so the existing network fallback can run.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx`
- `apps/web/src/features/channels-view/queries.test.ts`
- `apps/web/src/lib/queries/soup/graphql/create-predicate-query.test.ts`
- `apps/web/src/lib/queries/soup/graphql/items.test.ts`

## Prior art

_not recorded_

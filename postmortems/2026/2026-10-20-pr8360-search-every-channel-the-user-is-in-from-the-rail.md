---
pr: 8360
title: "fix(channels): search every channel the user is in from the rail"
date: 2026-10-20
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-dms/queries/search-pool.ts"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/queries/channel-list-search-pool.ts"
  - "apps/web/src/features/channels-view/queries/channel-search-source.test.ts"
  - "apps/web/src/features/channels-view/queries/channel-search-source.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): search every channel the user is in from the rail

[#8360](https://github.com/macro-inc/macro/pull/8360), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Chat rail search fuzzy-matched only the Soup `search` list (the newest hundred channels by `updated_at`) plus agent DMs, so a user in many support channels got "No results" for any channel that had fallen out of that window, and the name-mode service search returns no channels today to cover the gap. The rail's local pool is now the complete channel list the app already loads for `ChannelsContext`, mapped to channel entities with the viewer-resolved names the rail renders, and the search source sets loaded Soup rows over those entities explicitly so a matching row keeps its unread and preview metadata.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/channels-view.test.tsx`
- `apps/web/src/features/channels-view/queries/channel-search-source.test.ts`

## Prior art

_not recorded_

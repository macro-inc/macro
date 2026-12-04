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
source: enriched
---

# fix(channels): search every channel the user is in from the rail

[#8360](https://github.com/macro-inc/macro/pull/8360), merged 2026-10-20.

## Symptom

Searching the Chat rail by name could miss channels the user belonged to when they were outside the newest hundred.

## Root cause

The rail's local search used only the loaded unified-list search page and a separate agent DM pool. The server name search did not fill the missing channel results.

## Fix

Build `useChannelListSearchPool` from the complete channel query with resolved display names. Let loaded unified-list rows replace matching IDs in `channel-search-source.ts` so their unread and preview data is preserved.

## How it was found

_not recorded_

## Prevention

`channels-view/channels-view.test.tsx` and `channels-view/queries/channel-search-source.test.ts` cover the complete pool and loaded-row precedence.

## Prior art

None found.

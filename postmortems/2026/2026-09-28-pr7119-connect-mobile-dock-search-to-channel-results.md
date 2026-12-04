---
pr: 7119
title: "fix(web): connect mobile dock search to channel results"
date: 2026-09-28
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "apps/web/src/features/channels-view/queries/mobile-channel-search.test.ts"
  - "apps/web/src/features/channels-view/queries/mobile-channel-search.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(web): connect mobile dock search to channel results

[#7119](https://github.com/macro-inc/macro/pull/7119), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Connect the mobile dock search to the active Recent, Channels, or DMs tab.
- Merge instant local name matches with debounced, participant-only server search and pagination; suppress stale results and show a dedicated empty state.
- Keep search pagination independent of background browse refetches, and restore browse fetching state when search is cleared.

## How it was found

_not recorded_

## Prevention

- 56 channel-view tests pass, including regression tests for concurrent browse refetches, search pagination, debounce, short queries, and clearing search.
- TypeScript checking and `just check` pass (two pre-existing style warnings).
- Browser verification of the review fix was blocked by the shared browser profile being in use.

## Prior art

_not recorded_

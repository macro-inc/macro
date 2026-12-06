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
source: enriched
---

# fix(web): connect mobile dock search to channel results

[#7119](https://github.com/macro-inc/macro/pull/7119), merged 2026-09-28.

## Symptom

Mobile dock search did not search the active Recent, Channels, or DMs tab.

## Root cause

_not recorded_

## Fix

`channels-view.tsx` connects the dock search state to `useMobileChannelSearch` for the active tab. The hook combines local name matches with debounced participant-only search and keeps its pagination independent of browse refetches.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channels-view/channels-view.test.tsx` and `queries/mobile-channel-search.test.ts` cover dock integration, concurrent browse and search pagination, debounce, short queries, and clearing search.

## Prior art

None found.

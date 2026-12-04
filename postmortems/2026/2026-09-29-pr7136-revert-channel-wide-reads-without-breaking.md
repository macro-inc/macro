---
pr: 7136
title: "fix(web): revert channel-wide reads without breaking channel opens"
date: 2026-09-29
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/ChannelDetailView.test.tsx"
  - "apps/web/src/features/channels-view/components/ChannelDetailView.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(web): revert channel-wide reads without breaking channel opens

[#7136](https://github.com/macro-inc/macro/pull/7136), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Reverts macro-inc/macro#7128

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/channels-view.test.tsx`
- `apps/web/src/features/channels-view/components/ChannelDetailView.test.tsx`
- `apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_

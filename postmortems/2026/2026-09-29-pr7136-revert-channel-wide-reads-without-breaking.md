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
source: enriched
---

# fix(web): revert channel-wide reads without breaking channel opens

[#7136](https://github.com/macro-inc/macro/pull/7136), merged 2026-09-29.

## Symptom

Opening a Chat conversation could mark separate thread notifications read before the user opened those threads.

## Root cause

The Chat route and rail opted into channel-wide marking through `scopeChannelThreads: false`.

## Fix

Make `markChannelNotificationsSeenOnOpen` in `next-soup/utils.ts` always select the row's thread-scoped notifications. Move marking out of the rail selection path and preserve unread targeting and successful-open handling.

## How it was found

_not recorded_

## Prevention

`channels-view.test.tsx`, `ChannelDetailView.test.tsx`, `ChannelsRail.test.tsx`, and `next-soup/utils.test.ts` cover read scope and navigation.

## Prior art

- [#7128](https://github.com/macro-inc/macro/pull/7128): Introduced channel-wide read marking and is the stated revert target.
- [#6947](https://github.com/macro-inc/macro/pull/6947): Introduced navigation to the most recent unread notification.

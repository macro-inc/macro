---
pr: 6972
title: "fix(channels): keep channelId when opening a rail conversation"
date: 2026-09-25
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/channel/notification-selection.test.ts"
  - "apps/web/src/lib/queries/channel/notification-selection.ts"
severity: user-facing
source: enriched
---

# fix(channels): keep channelId when opening a rail conversation

[#6972](https://github.com/macro-inc/macro/pull/6972), merged 2026-09-25.

## Symptom

Clicking a channel in the Chat rail could show “Failed to open conversation” with a missing channel ID route error.

## Root cause

The selection spread a live channel object across asynchronous notification hydration. Its fields could change before the preview route read them.

## Fix

`ChannelsRail.tsx` captures the channel ID before hydration and builds an explicit preview selection with only message and thread target fields. `notification-selection.ts` also captures the ID before awaiting.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/utils.test.ts` and `apps/web/src/lib/queries/channel/notification-selection.test.ts` cover preview selection and stable channel identity.

## Prior art

- [#6947](https://github.com/macro-inc/macro/pull/6947): routed channel clicks to the most recent unread notification.

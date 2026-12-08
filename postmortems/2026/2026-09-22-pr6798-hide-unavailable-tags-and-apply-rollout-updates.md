---
pr: 6798
title: "fix(channels): hide unavailable tags and apply rollout updates"
date: 2026-09-22
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/rail/ChannelLabelRows.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelLabelRows.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/lib/analytics/posthog.test.tsx"
  - "apps/web/src/lib/analytics/posthog.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): hide unavailable tags and apply rollout updates

[#6798](https://github.com/macro-inc/macro/pull/6798), merged 2026-09-22.

## Symptom

The channel rail showed disabled tagging actions while labels were unavailable. Mounted consumers could also miss feature flag rollout changes.

## Root cause

The create menu checked the flag without checking label availability, and rollout updates did not propagate to mounted flag consumers.

## Fix

Gate the tagging menu on both flag and label readiness in `ChannelLabelRows.tsx`. Make rollout updates reactive and scope label dialogs to an owner disposed when the flag turns off.

## How it was found

_not recorded_

## Prevention

Add menu behavior coverage in `ChannelLabelRows.test.tsx` and rollout update coverage in `lib/analytics/posthog.test.tsx`.

## Prior art

None found.

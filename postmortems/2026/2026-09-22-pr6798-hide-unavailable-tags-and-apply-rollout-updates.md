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
source: backfilled
---

# fix(channels): hide unavailable tags and apply rollout updates

[#6798](https://github.com/macro-inc/macro/pull/6798), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Channel tag creation showed disabled actions while label data was loading or unavailable, and mounted feature-flag consumers did not react to later PostHog rollout updates.

Show the ordinary channel creation action until tagging is enabled and its label list is available. Apply subsequent rollout updates immediately and dismiss open label dialogs when the flag turns off. Normal channel and DM navigation remains available.

Validation: 30 channel/navigation tests, 4 PostHog regression tests, 2 label-query tests, TypeScript checking, and `just check`. Chromium checks cover the full rail with mocked external services: flag off/on, pending/failed/successful labels, live rollout changes, normal navigation, and dialog dismissal/reopening.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/rail/ChannelLabelRows.test.tsx`
- `apps/web/src/lib/analytics/posthog.test.tsx`

## Prior art

_not recorded_

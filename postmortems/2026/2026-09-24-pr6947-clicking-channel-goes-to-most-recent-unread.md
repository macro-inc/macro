---
pr: 6947
title: "fix: clicking channel goes to most recent unread notification"
date: 2026-09-24
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/channel/notification-selection.test.ts"
  - "apps/web/src/lib/queries/channel/notification-selection.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix: clicking channel goes to most recent unread notification

[#6947](https://github.com/macro-inc/macro/pull/6947), merged 2026-09-24.

## Symptom

Clicking a conversation in the Chat sidebar did not reliably open its newest unread message or thread reply.

## Root cause

_not recorded_

## Fix

`ChannelsRail.tsx` uses current notifications to pick the newest unread target and follows the latest-message fallback when none remain. A guarded asynchronous path handles channels whose notifications still need to load.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/utils.test.ts` and `apps/web/src/lib/queries/channel/notification-selection.test.ts` cover notification-based target selection.

## Prior art

None found.

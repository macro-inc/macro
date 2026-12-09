---
pr: 5307
title: "fix(bots): show all bot channels"
date: 2026-07-30
area: "bots"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Bots/BotCreatePage.tsx"
  - "apps/web/src/features/channel/Bots/BotCreationResult.tsx"
  - "apps/web/src/features/channel/Bots/BotDetailPage.tsx"
  - "apps/web/src/features/channel/Bots/ChannelMultiSelect.tsx"
  - "apps/web/src/features/channel/Bots/botChannelOptions.ts"
  - "apps/web/src/features/channel/Bots/tests/bot-channel-options.test.ts"
severity: user-facing
source: enriched
---

# fix(bots): show all bot channels

[#5307](https://github.com/macro-inc/macro/pull/5307), merged 2026-07-30.

## Symptom

The bot channel picker omitted team channels.

## Root cause

In `features/channel/Bots/BotCreatePage.tsx`, channel options were filtered to private channels only.

## Fix

Share `botAssignableChannelOptions` across creation and management surfaces to offer private and team channels. Normalize channel labels and sort the options by name.

## How it was found

_not recorded_

## Prevention

Add `features/channel/Bots/tests/bot-channel-options.test.ts` for supported channel types and ordering.

## Prior art

None found.

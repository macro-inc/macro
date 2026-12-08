---
pr: 10745
title: "fix(channels): show brand marks for posts made through MCP clients"
date: 2026-11-13
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/SenderIcon.test.tsx"
  - "apps/web/src/features/channel/Message/SenderIcon.tsx"
  - "apps/web/src/lib/core/component/BotMarkAvatar.tsx"
  - "apps/web/src/lib/core/component/UserIcon.tsx"
  - "apps/web/src/lib/core/component/firstPartyBotMark.ts"
severity: user-facing
source: enriched
---

# fix(channels): show brand marks for posts made through MCP clients

[#10745](https://github.com/macro-inc/macro/pull/10745), merged 2026-11-13.

## Symptom

Posts made through a connected MCP client showed a letter avatar even when the app shipped that client's mark.

## Root cause

In `SenderIcon.tsx`, sender icon selection did not resolve the registered client from `triggered_via` to a mark.

## Fix

The sender icon uses `mcpClientMark` to identify a recognized client by the first word of its name. `BotMarkAvatar.tsx` shares the rendering between bot and client marks and unknown clients keep initials.

## How it was found

_not recorded_

## Prevention

`channel/Message/SenderIcon.test.tsx` covers a known MCP client mark and an unknown client's fallback.

## Prior art

None found.

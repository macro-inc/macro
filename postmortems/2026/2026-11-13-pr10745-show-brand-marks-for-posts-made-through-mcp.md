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
source: backfilled
---

# fix(channels): show brand marks for posts made through MCP clients

[#10745](https://github.com/macro-inc/macro/pull/10745), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

A message a user posts through an MCP client is labeled with the client's registered name ("Claude", "Claude Code"). It drew a gray letter avatar instead of the client's logo. The shared bot mark list also lost its Claude entry when the @claude agent was removed in #8474.

## Fix

- `firstPartyBotMark.ts`: restore the Claude mark and add `mcpClientMark(clientName)`. It matches the first word of the client's registered name, lowercased, against the shipped marks: Claude, Cursor and Codex. So "Claude", "Claude Code" and "Claude Desktop" all get the Claude logo.
- `SenderIcon.tsx`: a post with `triggered_via` set to a known client draws that client's mark. An unknown client keeps its initial, as before.
- `BotMarkAvatar.tsx`: the mark avatar markup moves out of `UserIcon`, so first-party bots and MCP clients render it the same way.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/SenderIcon.test.tsx`

## Prior art

_not recorded_

---
pr: 9189
title: "fix(channels): open the user card from an agent's message avatar"
date: 2026-10-30
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/SenderIcon.test.tsx"
  - "apps/web/src/features/channel/Message/SenderIcon.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(channels): open the user card from an agent's message avatar

[#9189](https://github.com/macro-inc/macro/pull/9189), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Hovering a person's avatar beside a channel message opens their user card, but an agent's avatar opened nothing, so there was no way to reach an agent's settings from its messages.

## Fix

- `SenderIcon` wraps bot sender avatars (team agents drawn by `BotIcon`, first-party agents drawn by `UserIcon`) in `UserCardTrigger`, which already carries the agent Settings action. On touch, a tap opens the same card as a sheet.
- Tests cover team agents, first-party agents, and people (unchanged).
- Agent guide notes the agent avatar card.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/SenderIcon.test.tsx`

## Prior art

_not recorded_

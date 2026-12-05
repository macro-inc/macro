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
source: enriched
---

# fix(channels): open the user card from an agent's message avatar

[#9189](https://github.com/macro-inc/macro/pull/9189), merged 2026-10-30.

## Symptom

An agent avatar beside a channel message did not open a card, so the agent settings were inaccessible from the avatar.

## Root cause

`SenderIcon.tsx` rendered bot avatars without `UserCardTrigger`.

## Fix

The icon wraps first-party and team agent avatars in the shared trigger. Hover opens the user card on desktop and tap opens its sheet on touch.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Message/SenderIcon.test.tsx` covers the two agent types and people.

## Prior art

None found.

---
pr: 6493
title: "fix(channels): gate query reads until ready"
date: 2026-09-16
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/use-channel-bot-mention-users.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): gate query reads until ready

[#6493](https://github.com/macro-inc/macro/pull/6493), merged 2026-09-16.

## Symptom

Cold channel loads or pending reply and mention queries could suspend parts of the channel UI.

## Root cause

The message index read `.data` before `EntityLoadGate` existed, and other components used individual loading or success checks before reading their queries.

## Fix

Apply `queryReadyGate` in `Channel.tsx`, `ChannelThread.tsx` and the bot mention hook before reading query data. Supply the existing empty or undefined fallback while each query is pending.

## How it was found

_not recorded_

## Prevention

Add manual verification steps for cold loads and pending replies to `docs/AGENT_GUIDE/channels.md`.

## Prior art

- [#4785](https://github.com/macro-inc/macro/pull/4785): Earlier channel fix for a query causing unexpected Suspense behavior.

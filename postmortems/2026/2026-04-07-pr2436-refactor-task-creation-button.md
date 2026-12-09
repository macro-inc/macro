---
pr: 2436
title: "fix(channels): refactor task creation button"
date: 2026-04-07
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/create-channel-message-actions.ts"
  - "js/app/packages/channel/Message/ActionMenu.tsx"
  - "js/app/packages/channel/Message/types.ts"
severity: user-facing
source: enriched
---

# fix(channels): refactor task creation button

[#2436](https://github.com/macro-inc/macro/pull/2436), merged 2026-04-07.

## Symptom

_not recorded_

## Root cause

The channel message `ActionMenu` called block-specific ID, name, and split hooks to open
task compose.

## Fix

`js/app/packages/channel/Message/ActionMenu.tsx` exposes task creation as a message
action. The channel component supplies the callback and opens task compose with the
channel mention, while `create-channel-message-actions.ts` passes the callback through.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

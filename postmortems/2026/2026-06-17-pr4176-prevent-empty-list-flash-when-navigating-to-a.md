---
pr: 4176
title: "fix(channel): prevent empty-list flash when navigating to a message"
date: 2026-06-17
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/core/component/AI/component/tool/Search.tsx"
  - "js/app/packages/queries/channel/channel-messages.ts"
severity: user-facing
source: enriched
---

# fix(channel): prevent empty-list flash when navigating to a message

[#4176](https://github.com/macro-inc/macro/pull/4176), merged 2026-06-17.

## Symptom

Jumping to an unloaded channel message could flash an empty list and clear the pending highlight.

## Root cause

Changing the channel message query to a centered page dropped the previous data before the new page loaded.

## Fix

The messages query uses previous data as a placeholder only for the same channel. `Channel.tsx` removes the highlight reassertion effect, and search hits use `navigateToChannelMessage`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3897](https://github.com/macro-inc/macro/pull/3897): Added the highlight reassertion this change removes.
- [#3093](https://github.com/macro-inc/macro/pull/3093): Addressed empty channel lists in the load-around path.

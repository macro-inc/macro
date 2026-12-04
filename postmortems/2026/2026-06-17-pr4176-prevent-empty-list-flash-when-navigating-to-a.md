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
source: backfilled
---

# fix(channel): prevent empty-list flash when navigating to a message

[#4176](https://github.com/macro-inc/macro/pull/4176), merged 2026-06-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adds `keepPreviousData` to the channel messages query so navigating to an unloaded message keeps the prior page visible while the centered page loads, instead of flashing the list empty and clearing the pending message selection (the placeholder is scoped to the same channel so switching channels never shows another channel's pages). This makes the highlight re-assert `createEffect` redundant, so it's removed, and search channel-message hits now route through `navigateToChannelMessage` to match the reference-click path.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

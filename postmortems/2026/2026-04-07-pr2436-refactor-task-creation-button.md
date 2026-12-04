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
source: backfilled
---

# fix(channels): refactor task creation button

[#2436](https://github.com/macro-inc/macro/pull/2436), merged 2026-04-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- no longer uses block or history specific hooks in primitive component.
- Pushes task creation up to message actions

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

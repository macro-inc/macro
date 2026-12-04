---
pr: 6982
title: "fix(call): channel call panel"
date: 2026-09-25
area: "call"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ActiveCallMessage.tsx"
  - "apps/web/src/features/channel/Channel/tests/active-call-message.test.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(call): channel call panel

[#6982](https://github.com/macro-inc/macro/pull/6982), merged 2026-09-25.

## Symptom

Joining from the active-call panel above the channel composer could leave the user on the message tab.

## Root cause

The button called `joinChannelCall` directly and had no tab-change callback.

## Fix

Use the shared `useCall` hook in `ActiveCallMessage.tsx` and switch to `getCallJoinTab()` after joining. Use the same hook to hide the banner when already in that channel's call.

## How it was found

_not recorded_

## Prevention

`channel/Channel/tests/active-call-message.test.tsx` clicks Join and asserts that call controls appear.

## Prior art

None found.

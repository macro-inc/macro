---
pr: 6683
title: "fix(channel): keep selected message edit shortcuts in scope"
date: 2026-09-22
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/create-channel-hotkeys.ts"
  - "apps/web/src/features/channel/Channel/tests/selection-hotkeys.test.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-hotkeys.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(channel): keep selected message edit shortcuts in scope

[#6683](https://github.com/macro-inc/macro/pull/6683), merged 2026-09-22.

## Symptom

Pressing E on a selected incoming channel message could mark its channel done in Home. On an incoming reply it could instead edit the user's selected root message.

## Root cause

When the selected message's Edit action was disabled, nested hotkey dispatch continued into the parent scope.

## Fix

Register hidden E handlers after the actual edit commands in the channel and thread hotkey modules. Consume the key when a message is selected but cannot be edited, preserving the edit path for owned messages.

## How it was found

The PR body documents a local browser reproduction and a failing nested-dispatch test for the reply case.

## Prevention

Add nested shortcut dispatch tests in `features/channel/Channel/tests/selection-hotkeys.test.tsx` for owned and incoming messages, replies, selection clearing and input focus.

## Prior art

None found.

---
pr: 6187
title: "fix(channel): start typing from composer text changes"
date: 2026-09-03
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
severity: user-facing
source: enriched
---

# fix(channel): start typing from composer text changes

[#6187](https://github.com/macro-inc/macro/pull/6187), merged 2026-09-03.

## Symptom

Opening a channel could show other users a typing indicator before the composer was edited.

## Root cause

`ChannelInput` called `typingTracker.keystroke()` from the initial `MarkdownShell` change callback, which also runs for hydration and snapshot restore.

## Fix

Gate typing signals on the composer being connected and the trimmed markdown value changing. Disable the gate during snapshot application in `ChannelInput.tsx`.

## How it was found

_not recorded_

## Prevention

`input-slots.test.tsx` covers empty and draft hydration, snapshot restore, and typing after a real markdown change.

## Prior art

None found.

---
pr: 2706
title: "fix(channel): prevent default click reactions"
date: 2026-04-20
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Message/ActionMenu.tsx"
  - "js/app/packages/channel/Message/ReactionChip.tsx"
  - "js/app/packages/channel/Message/Reactions.tsx"
severity: user-facing
source: enriched
---

# fix(channel): prevent default click reactions

[#2706](https://github.com/macro-inc/macro/pull/2706), merged 2026-04-20.

## Symptom

Clicking channel reactions or the message action bar could also trigger a parent click handler.

## Root cause

`ActionMenu.tsx`, `ReactionChip.tsx`, and `Reactions.tsx` let click events propagate beyond their controls.

## Fix

Stop propagation at the channel action menu, reaction chips, and reaction picker trigger. These clicks stay within the control that handles them.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

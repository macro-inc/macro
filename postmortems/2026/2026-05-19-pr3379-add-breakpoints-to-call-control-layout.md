---
pr: 3379
title: "fix(calls): add breakpoints to call control layout"
date: 2026-05-19
area: "calls"
crates: []
paths:
  - "js/app/packages/channel/Call/CallOverlay.tsx"
  - "js/app/packages/channel/Call/ChannelCallButton.tsx"
  - "js/app/packages/channel/Call/call-panel-breakpoints.ts"
severity: user-facing
source: enriched
---

# fix(calls): add breakpoints to call control layout

[#3379](https://github.com/macro-inc/macro/pull/3379), merged 2026-05-19.

## Symptom

Call controls became crowded in narrow splits.

## Root cause

The call overlay and channel call button used the same layout at every split width.

## Fix

The call controls use the split width and shared 720 px and 420 px breakpoints. `CallOverlay.tsx` condenses labels and sharing controls based on available width, and `ChannelCallButton.tsx` suppresses its in-call label in very narrow splits.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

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
source: backfilled
---

# fix(calls): add breakpoints to call control layout

[#3379](https://github.com/macro-inc/macro/pull/3379), merged 2026-05-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Call control button layout clutters on narrow splits. Create 2 call overlay specific breakpoints to simplify UI based on split width. Remove descriptive labels and share toggle depending on space.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

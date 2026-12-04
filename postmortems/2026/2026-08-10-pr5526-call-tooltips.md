---
pr: 5526
title: "fix(calls): call tooltips"
date: 2026-08-10
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallControls/CallControlsDefaultAndPanelRow.tsx"
severity: user-facing
source: enriched
---

# fix(calls): call tooltips

[#5526](https://github.com/macro-inc/macro/pull/5526), merged 2026-08-10.

## Symptom

The call control buttons lacked hover tooltips.

## Root cause

The controls exposed accessible button labels without rendering tooltip content.

## Fix

Wrap the call controls with shared tooltips in `apps/web/src/features/channel/Call/CallControls/CallControlsDefaultAndPanelRow.tsx`. Use action labels such as mute and unmute based on control state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

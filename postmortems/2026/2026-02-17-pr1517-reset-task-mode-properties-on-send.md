---
pr: 1517
title: "fix(channels): reset task mode properties on send"
date: 2026-02-17
area: "channels"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/block-channel/hooks/taskmode.tsx"
severity: user-facing
source: enriched
---

# fix(channels): reset task mode properties on send

[#1517](https://github.com/macro-inc/macro/pull/1517), merged 2026-02-17.

## Symptom

Task properties from one channel message could carry over to the next submission.

## Root cause

`BaseInput` left the task-mode property values in its hook state after sending.

## Fix

`useTaskMode` exposes `resetTaskProperties` to clear the property store. `BaseInput` calls it after send.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

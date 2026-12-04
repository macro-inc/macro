---
pr: 4698
title: "fix(style): Adjust call recording callback button to not look huge"
date: 2026-07-10
area: "style"
crates: []
paths:
  - "js/app/packages/block-call/component/CallRecording/CallRecordingSplitHeader.tsx"
  - "js/app/packages/ui/components/Button.tsx"
  - "js/app/packages/ui/components/ButtonGroup.tsx"
severity: user-facing
source: enriched
---

# fix(style): Adjust call recording callback button to not look huge

[#4698](https://github.com/macro-inc/macro/pull/4698), merged 2026-07-10.

## Symptom

The callback button in the call recording header looked larger than the adjacent header controls.

## Root cause

`CallRecordingSplitHeader.tsx` used `icon-sm`, and the shared button sizes had no `icon-xs` option.

## Fix

`Button.tsx` and `ButtonGroup.tsx` add extra-small sizing. The call recording header uses `icon-xs` for its callback action.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

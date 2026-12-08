---
pr: 728
title: "fix(task): re add portal scoping for in-modal popovers"
date: 2025-12-19
area: "task"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/PopoverSplitRenderer.tsx"
  - "js/app/packages/block-md/component/ComposeTask.tsx"
severity: user-facing
source: enriched
---

# fix(task): re add portal scoping for in-modal popovers

[#728](https://github.com/macro-inc/macro/pull/728), merged 2025-12-19.

## Symptom

_not recorded_

## Root cause

`PopoverSplitModal` in `PopoverSplitRenderer.tsx` lacked a portal scope, and `ComposeTask.tsx` did not select a local scope for controls rendered in a popover split.

## Fix

`PopoverSplitRenderer.tsx` adds `portal-scope` to `Dialog.Content`. `ComposeTask.tsx` requires a split context and passes `local` portal scope inside popover splits and `block` elsewhere.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

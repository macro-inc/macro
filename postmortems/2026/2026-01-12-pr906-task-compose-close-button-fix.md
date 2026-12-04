---
pr: 906
title: "fix(tasks): task compose close button fix"
date: 2026-01-12
area: "tasks"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitDrawer.tsx"
  - "js/app/packages/block-md/component/ComposeTask.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): task compose close button fix

[#906](https://github.com/macro-inc/macro/pull/906), merged 2026-01-12.

## Symptom

The task composer close action could leave the composer open.

## Root cause

`ComposeTask` restricted one close call to popovers and left the draft-saving close path without an explicit split close.

## Fix

`ComposeTask.tsx` closes the split in both paths and displays the submit shortcut. `SplitDrawer.tsx` removes the extra one-pixel offset from drawer placement.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

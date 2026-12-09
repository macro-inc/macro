---
pr: 3995
title: "fix(task/compose): use proper line wrapped editor for title"
date: 2026-06-11
area: "task/compose"
crates: []
paths:
  - "js/app/packages/block-md/component/ComposeTask.tsx"
severity: user-facing
source: enriched
---

# fix(task/compose): use proper line wrapped editor for title

[#3995](https://github.com/macro-inc/macro/pull/3995), merged 2026-06-11.

## Symptom

_not recorded_

## Root cause

The task title input in `ComposeTask.tsx` lacked the wrapping editor behavior added in this patch.

## Fix

`ComposeTask.tsx` uses a Lexical-based title editor with visual line wrapping and single-line title handling. It wires the editor to the emoji menu and existing title value.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

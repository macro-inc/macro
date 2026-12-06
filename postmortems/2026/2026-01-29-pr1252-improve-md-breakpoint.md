---
pr: 1252
title: "fix: improve md breakpoint"
date: 2026-01-29
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/Notebook.tsx"
severity: user-facing
source: enriched
---

# fix: improve md breakpoint

[#1252](https://github.com/macro-inc/macro/pull/1252), merged 2026-01-29.

## Symptom

The notebook could become too narrow in its small comment layout.

## Root cause

The `sm` threshold in `BreaksPoints` did not account for the small layout's extra padding.

## Fix

`Notebook.tsx` adds 260 pixels to the `sm` breakpoint. The layout changes modes at a wider viewport to accommodate the padding.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

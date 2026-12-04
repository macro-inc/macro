---
pr: 3643
title: "fix(md): remove jank legacy jk handlers from md block to fix focus bug"
date: 2026-05-29
area: "md"
crates: []
paths:
  - "js/app/packages/app/component/useNavigatedFromJK.ts"
  - "js/app/packages/block-md/component/Notebook.tsx"
severity: user-facing
source: enriched
---

# fix(md): remove jank legacy jk handlers from md block to fix focus bug

[#3643](https://github.com/macro-inc/macro/pull/3643), merged 2026-05-29.

## Symptom

_not recorded_

## Root cause

`Notebook.tsx` conditioned both title and body editor autofocus on `useNavigatedFromJK`.

## Fix

The notebook removes the navigation condition, enables title autofocus, and stops requesting body autofocus. `useNavigatedFromJK.ts` also recognizes start-of-list step and selection hotkeys.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

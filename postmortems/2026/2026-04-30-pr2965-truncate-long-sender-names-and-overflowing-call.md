---
pr: 2965
title: "fix(soup): truncate long sender names and overflowing call snippets"
date: 2026-04-30
area: "soup"
crates: []
paths:
  - "js/app/packages/core/util/searchHighlight.tsx"
  - "js/app/packages/entity/src/components/DisplayName.tsx"
  - "js/app/packages/entity/src/composed/list-entity/call.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): truncate long sender names and overflowing call snippets

[#2965](https://github.com/macro-inc/macro/pull/2965), merged 2026-04-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Default 30-char ellipsis on `DisplayName` so an obnoxiously long sender first name (e.g. `"HELLO".repeat(20)`) no longer blows out call/channel/task/notification rows.
- `windowSearchMatch` reserves the match length in its `totalBudget`. Previously when the highlight sat at the end of a snippet, the trimmed result exceeded the container width by the match length, so the highlighted term and any trailing chars were clipped off-screen.
- `CallWideContent`'s snippet div now uses `truncate` instead of `overflow-hidden`, so any residual overflow (e.g. from the `CHAR_WIDTH_PX` underestimate) renders a clean `…` instead of silent clipping.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

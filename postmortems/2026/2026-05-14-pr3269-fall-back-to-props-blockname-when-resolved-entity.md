---
pr: 3269
title: "fix(mentions): fall back to props.blockName when resolved entity is unknown"
date: 2026-05-14
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "js/bun.lock"
severity: user-facing
source: backfilled
---

# fix(mentions): fall back to props.blockName when resolved entity is unknown

[#3269](https://github.com/macro-inc/macro/pull/3269), merged 2026-05-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Pasting a freshly-created task's link could route to `/app/unknown/{id}` when a thin preview refetch overwrote the optimistic cache. Fall back to `props.blockName` (URL-supplied) in `DocumentMention.resolvedBlockName` when the loaded entity classifies as `'unknown'`, instead of letting routing degrade.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

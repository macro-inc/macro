---
pr: 1723
title: "fix: front end optimize search response handling"
date: 2026-02-27
area: "repo"
crates: []
paths:
  - "js/app/packages/core/util/searchHighlight.tsx"
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: backfilled
---

# fix: front end optimize search response handling

[#1723](https://github.com/macro-inc/macro/pull/1723), merged 2026-02-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- don't preload both narrow/wide layouts at once, only do one or the other
- use an optimized HighlightRender for email snippet so there's a lot less overhead than StaticMarkdown because we're just find macro_em regex and adding css styles

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

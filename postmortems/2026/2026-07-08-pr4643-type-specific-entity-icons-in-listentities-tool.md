---
pr: 4643
title: "fix(tags): type-specific entity icons in ListEntities tool results"
date: 2026-07-08
area: "tags"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/tool/ListEntities.tsx"
severity: user-facing
source: backfilled
---

# fix(tags): type-specific entity icons in ListEntities tool results

[#4643](https://github.com/macro-inc/macro/pull/4643), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

ListEntities tool result rows now render each document's real entity icon (task, pdf, canvas, code, ...) via EntityIcon and the item's subType/fileType, instead of a generic md icon. Search results already use EntityRowIcon so no change needed there.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

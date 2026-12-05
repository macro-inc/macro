---
pr: 7006
title: "fix(web): stop magic chips logging a load their unmount abandoned"
date: 2026-09-25
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/create-magic-chip-model.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/create-magic-chip-model.ts"
severity: user-facing
source: enriched
---

# fix(web): stop magic chips logging a load their unmount abandoned

[#7006](https://github.com/macro-inc/macro/pull/7006), merged 2026-09-25.

## Symptom

Scrolling over agent announcements could produce repeated Magic Chip session-fold errors in the browser console.

## Root cause

A virtualized chip could unmount during loading, release the last session reference, and then log the resulting load or snapshot rejection as a fault.

## Fix

In `create-magic-chip-model.ts`, the rejection handler returns after the chip has released its session. Failures on mounted chips still log.

## How it was found

_not recorded_

## Prevention

`create-magic-chip-model.test.ts` rejects loads for both mounted and unmounted chips and checks the logging behavior.

## Prior art

None found.

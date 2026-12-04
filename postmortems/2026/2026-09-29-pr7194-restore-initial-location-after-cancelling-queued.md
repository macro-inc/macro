---
pr: 7194
title: "fix(pdf): restore initial location after cancelling queued target"
date: 2026-09-29
area: "pdf"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pdf/component/PdfDocument.test.tsx"
  - "apps/web/src/features/block-pdf/component/PdfDocument.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(pdf): restore initial location after cancelling queued target

[#7194](https://github.com/macro-inc/macro/pull/7194), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clearing a queued PDF route target before the viewer is ready now restores the normal initial location, while newer mention targets and already-applied navigation retain their position. Adds regression coverage for both readiness gates and completed navigation; 65 focused PDF/search tests, 9,470 CI tests, full frontend TypeScript checking, and `just check` pass. Preview browser checks pass for opening a PDF target, clearing it, and repeating it after scrolling away, with no page errors.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-pdf/component/PdfDocument.test.tsx`

## Prior art

_not recorded_

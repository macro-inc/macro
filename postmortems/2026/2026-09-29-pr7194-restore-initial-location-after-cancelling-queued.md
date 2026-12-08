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
source: enriched
---

# fix(pdf): restore initial location after cancelling queued target

[#7194](https://github.com/macro-inc/macro/pull/7194), merged 2026-09-29.

## Symptom

Clearing a PDF route target while the viewer loaded could leave the PDF at the wrong initial location.

## Root cause

In `PdfDocument.tsx`, `imperativeNavigationQueued` permanently suppressed initial restoration as soon as a targeted navigation was queued.

## Fix

Separate pending target state from `targetedNavigationStarted`. Restore the normal position when the target clears before navigation starts, while keeping newer imperative targets and applied positions.

## How it was found

_not recorded_

## Prevention

`block-pdf/component/PdfDocument.test.tsx` covers both readiness gates, a newer target, and cancellation after a target was applied.

## Prior art

- [#7122](https://github.com/macro-inc/macro/pull/7122): Routed content targets through the shared pane navigation used by PDFs.

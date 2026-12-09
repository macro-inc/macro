---
pr: 6893
title: "fix(pdf): anchor the selection menu to the selected text"
date: 2026-09-24
area: "pdf"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pdf/PdfViewer/InternalPDFViewer.ts"
  - "apps/web/src/features/block-pdf/component/PDFPopup.tsx"
  - "apps/web/src/features/block-pdf/util/pdfjsUtils.ts"
  - "apps/web/src/lib/core/component/GeneralizedPopup/Popup.tsx"
severity: user-facing
source: enriched
---

# fix(pdf): anchor the selection menu to the selected text

[#6893](https://github.com/macro-inc/macro/pull/6893), merged 2026-09-24.

## Symptom

The PDF selection menu could appear above the wrong line, centered across the page or behind highlights.

## Root cause

The viewer anchored to a padded text span, and `z-highlight-menu` was set on an unpositioned inner popup surface.

## Fix

Compute the selected text bounds clipped to the page's text layer in `pdfjsUtils.ts` and use them in `InternalPDFViewer.ts`. Move the stacking class to the positioned `PDFPopup` container.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

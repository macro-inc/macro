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
source: backfilled
---

# fix(pdf): anchor the selection menu to the selected text

[#6893](https://github.com/macro-inc/macro/pull/6893), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The PDF selection menu anchored to the bounding box of the text-layer span holding the selection's focus. Those spans are padded out to the page edges to widen the selection hit area, so the anchor was a page-wide box running from the selected line to the bottom of the page. `bottom` placement overflowed, floating-ui flipped to the top of that box, and the menu landed on the line above, centred on the page rather than the selection. It now anchors to the union of the selected glyph rects on that page, clipped to the page's text layer and filtered the same way highlight rects are, so it sits just below the selection and flips above only when there is no room. The precise share location, which came from the same padded rect, now covers the selected text too.

The menu also lost the paint order to highlights beneath it: `z-highlight-menu` sat on the unpositioned inner surface of `GeneralizedPopup`, where it had no effect, while the positioned `PopupPositioner` container stacked at `auto` ahead of the highlight layer. The PDF popup now passes `z-highlight-menu` to the container, the same way the markdown popup passes `z-action-menu`, and the dead class on the inner surface is gone.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

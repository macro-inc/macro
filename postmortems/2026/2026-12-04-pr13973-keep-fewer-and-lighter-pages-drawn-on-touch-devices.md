---
pr: 13973
title: "fix(pdf): keep fewer and lighter pages drawn on touch devices"
date: 2026-12-04
area: "pdf"
crates:
  - "web"
paths:
  - "apps/web/docs/native-reload-diagnostics.md"
  - "apps/web/src/features/block-pdf/PdfViewer/InternalPDFViewer.ts"
  - "apps/web/src/features/block-pdf/PdfViewer/render-budget.test.ts"
  - "apps/web/src/features/block-pdf/PdfViewer/render-budget.ts"
  - "apps/web/src/features/block-pdf/browser-test/playwright.config.ts"
  - "apps/web/src/features/block-pdf/browser-test/render-budget.browser.e2e.ts"
  - "apps/web/src/features/block-pdf/browser-test/render-budget.html"
  - "apps/web/src/features/block-pdf/browser-test/render-budget.tsx"
  - "apps/web/src/features/block-pdf/component/Document.tsx"
  - "apps/web/src/features/block-pdf/signal/pdfViewer.tsx"
  - "apps/web/src/features/block-pdf/util/parse-pdf-document.ts"
  - "apps/web/src/features/drive-view/queries/pdf-document.ts"
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/observability/document-lifecycle.test.ts"
  - "apps/web/src/observability/document-lifecycle.ts"
  - "postmortems/2026/2026-12-04-pr13973-keep-fewer-and-lighter-pages-drawn-on-touch-devices.md"
severity: user-facing
source: written
---

# fix(pdf): keep fewer and lighter pages drawn on touch devices

[#13973](https://github.com/macro-inc/macro/pull/13973), not yet merged.

## Symptom

On iPhones the app's WebContent process was killed within about a minute of
opening a long PDF, sometimes again after each automatic reload, which reopened
the same PDF.

## Root cause

The pdf.js fork keeps the last 20 drawn pages (`DEFAULT_CACHE_SIZE = 20`), each
with a canvas at the screen's full density (3x on Pro iPhones) and its text and
overlay layers. Reading a long PDF on a phone held about 117 MB of canvas
pixels at fit width and 400 MB zoomed, on top of a WebContent process that was
often already near its limit.

Pages released from that buffer also kept their text layers: each page view's
pdf.js `TextHighlighter` still mapped the spans of the last text layer it drew,
which kept the detached layer, its listeners and its text content alive until
the viewer closed. On every device, each page read added about 0.7 MB that
stayed until the PDF closed (about 40 MB after reading 62 pages of a 164-page
PDF, measured on an iPhone simulator).

## Fix

Touch devices keep at most 6 drawn pages (never fewer than twice the visible
pages plus one), releasing the ones farthest from the screen. Phones draw
canvases at 2 pixels per CSS pixel at most, at any zoom, under the platform's
own canvas cap; only that platform cap marks a page as restricted, so a zoom
still draws the page again instead of stretching it. The PDF's size and page count are now recorded when it opens
and reported on the next `native_webview_started`, so a later termination says
what was open. Once a page is no longer drawn, the viewer clears its
highlighter's mapping; pdf.js maps the page again when it draws.

## How it was found

A teammate's report of a PDF they could not leave; native termination
telemetry showed kills clustered seconds after PDF opens, and a simulator
measurement of the PDF path with a synthetic PDF of the same shape.

## Prevention

`render-budget.browser.e2e.ts` reads a 40-page PDF in phone and tablet
emulation and fails if more than the budget stays drawn or a phone canvas
exceeds 2x or a zoomed page is stretched instead of drawn again, and
fails if the text layer spans of released pages survive garbage collection;
`render-budget.test.ts` covers the release order and the pixel
budget.

## Prior art

None found (searched postmortems, PdfViewer history and merged fix PRs for pdf
memory, canvas, buffer, WebContent and termination).

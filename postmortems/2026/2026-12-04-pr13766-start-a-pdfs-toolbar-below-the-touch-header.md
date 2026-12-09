---
pr: 13766
title: "fix(drive): start a PDF's toolbar below the touch header"
date: 2026-12-04
area: "drive"
crates: []
paths:
  - "apps/web/src/features/drive-view/AGENTS.md"
  - "apps/web/src/features/drive-view/browser-test/pdf-detail-frame.browser.e2e.ts"
  - "apps/web/src/features/drive-view/browser-test/pdf-detail-frame.html"
  - "apps/web/src/features/drive-view/browser-test/pdf-detail-frame.tsx"
  - "apps/web/src/features/drive-view/browser-test/vite.config.ts"
  - "apps/web/src/features/drive-view/components/pdf-detail-frame.tsx"
  - "apps/web/src/features/drive-view/views/PdfDetail.tsx"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13766-start-a-pdfs-toolbar-below-the-touch-header.md"
severity: user-facing
source: written
---

# fix(drive): start a PDF's toolbar below the touch header

[#13766](https://github.com/macro-inc/macro/pull/13766).

## Symptom

On a phone or tablet, a PDF opened from Drive drew its toolbar row (page
number, Text Box, Signature, Comment, Show Tabs) from the top of the pane, in
the band of the floating header: the file's name pill covered Text Box and
"Show details" covered Show Tabs, so neither took a tap.

## Root cause

On touch the pane's header floats over full-frame content and reserves its
height as `--mobile-content-inset-top`; each view clears it itself. Drive's
PDF view (`PdfDetail`) put its toolbar row above the viewer and never read the
inset. Only the viewer's scroller cleared the header (`block.css`, phones
only), so on a phone the page started below the header while the row above it
stayed under it.

## Fix

`PdfDetailFrame` holds the toolbar row and the viewer: on touch it pads by the
inset and zeroes the inset for the viewer below the row, the pattern of the
Word editor and CRM record views, so the page doesn't pad for the header a
second time and the find bar sits 8px under the toolbar. A host that already
cleared the header and zeroed the inset (the Word block's PDF preview) gets no
padding from the frame.

## How it was found

Dev verification of the PDF find bar's placement on a phone.

## Prevention

Drive's browser suite puts the real frame in a phone pane under a floating
header, with the PDF block's stylesheet: the toolbar must start below the
header, each tool must take a tap, the first page must sit only its own margin
below the toolbar, and the find bar 8px under it. It fails on the previous
layout (toolbar at 0 under a 53px header; with that check removed, the name
pill intercepts the tap on Text Box) and with the padding but not the zeroed
inset (the page lands 53px lower).

## Prior art

- [#13750](https://github.com/macro-inc/macro/pull/13750): the Word editor's
  pane pads by the inset and its PDF preview zeroes it; the same convention,
  applied here to the PDF view the preview renders.
- [#8395](https://github.com/macro-inc/macro/pull/8395): CRM record views pad
  their header by the inset and zero it for the content below.
- [#13749](https://github.com/macro-inc/macro/pull/13749): the PDF find bar
  reads the inset; its postmortem notes that Drive's toolbar row stayed under
  the header.
- [#4146](https://github.com/macro-inc/macro/pull/4146): phone panes became
  full-frame under floating chrome, which is why each view clears it.

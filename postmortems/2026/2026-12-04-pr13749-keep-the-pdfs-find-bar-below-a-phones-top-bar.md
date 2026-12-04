---
pr: 13749
title: "fix(pdf): keep the PDF's find bar below a phone's top bar and inside the screen"
date: 2026-12-04
area: "pdf"
crates: []
paths:
  - "apps/web/src/features/block-pdf/browser-test/find-bar-phone.browser.e2e.ts"
  - "apps/web/src/features/block-pdf/browser-test/fixture.tsx"
  - "apps/web/src/features/block-pdf/browser-test/playwright.config.ts"
  - "apps/web/src/features/block-pdf/browser-test/vite.config.ts"
  - "apps/web/src/features/block-pdf/component/Document.tsx"
  - "apps/web/src/features/block-pdf/component/SimpleSearch.tsx"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13749-keep-the-pdfs-find-bar-below-a-phones-top-bar.md"
severity: user-facing
source: written
---

# fix(pdf): keep the PDF's find bar below a phone's top bar and inside the screen

[#13749](https://github.com/macro-inc/macro/pull/13749).

## Symptom

On a phone, a PDF that fills the screen (opened from Search or its own link)
opened its find bar (Cmd+F on a keyboard) under the floating top bar: the top bar's "Show
details" button covered the bar's close button, so a tap opened the details
instead of closing the bar. The bar was also wider than the screen (418px on
a 390px phone), so its field started off the left edge.

## Root cause

The bar's wrapper in `Document.tsx` placed it 16px from the top and right of
the viewer at its natural width. On touch the pane's top bar floats over the
viewer and reserves its height as `--mobile-content-inset-top`, which the
channel's and spreadsheet's find bars use and the PDF's did not; nor did it
cap its width to the pane. In Drive the viewer sits below a toolbar row, so
in a phone's browser the bar landed at the top bar's bottom edge instead of
under it.

## Fix

The bar carries its own placement (`SimpleSearch`), with the channel's phone
rule: below the inset by 0.5rem, 0.75rem from the right, `w-80`, and no wider
than the pane. On desktop it keeps its place, capped to the pane's width.

## How it was found

Dev verification of the PDF find bar's focus fix on a phone.

## Prevention

The PDF find bar's browser test now loads the app's styles and gains a phone
project (iPhone viewport): the bar must open below a floating top bar of the
inset's height, inside the screen, and close on a tap of its close button. It
fails on the previous placement (y=16 under a 53px bar) and without the width
cap (x below 0).

## Prior art

- [#4146](https://github.com/macro-inc/macro/pull/4146): made phone panes full-frame under floating chrome and moved overlays such as the canvas's floating menu below `--mobile-content-inset-top`; the PDF's find bar stayed at `top-4`.
- [#8387](https://github.com/macro-inc/macro/pull/8387): the spreadsheet adopted the channel's compact top-right find bar, with a mobile browser test.
- [#8766](https://github.com/macro-inc/macro/pull/8766), [#8775](https://github.com/macro-inc/macro/pull/8775): content under the floating phone header must clear `--mobile-content-inset-top`; surfaces without it were fixed one at a time.
- [#7170](https://github.com/macro-inc/macro/pull/7170): the touch header's islands take taps, so anything they overlap can't be tapped.

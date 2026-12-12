---
pr: 1161
title: "fix(pdf): keep comment cards inside the view beside the page"
date: 2026-12-12
area: "pdf"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pdf/PdfViewer/CommentColumnViewer.ts"
  - "apps/web/src/features/block-pdf/PdfViewer/EventBus.ts"
  - "apps/web/src/features/block-pdf/PdfViewer/InternalPDFViewer.ts"
  - "apps/web/src/features/block-pdf/PdfViewer/comment-column.test.ts"
  - "apps/web/src/features/block-pdf/PdfViewer/comment-column.ts"
  - "apps/web/src/features/block-pdf/PdfViewer/index.ts"
  - "apps/web/src/features/block-pdf/component/Document.tsx"
  - "apps/web/src/features/block-pdf/component/RightMarginLayout.tsx"
  - "apps/web/src/features/block-pdf/primitives/pdf-viewer-runtime.ts"
  - "apps/web/src/features/block-pdf/signal/viewerThreeColumnLayout.ts"
  - "apps/web/src/features/block-pdf/store/comments/commentStore.ts"
  - "apps/web/src/features/block-pdf/util/comment-thread-clicks.test.ts"
  - "apps/web/src/features/block-pdf/util/comment-thread-clicks.ts"
  - "apps/web/src/lib/core/comments/MinimizedThreads.tsx"
  - "apps/web/src/lib/core/comments/Thread.test.tsx"
  - "postmortems/2026/2026-12-12-pr1161-keep-comment-cards-inside-the-view-beside-the-page.md"
severity: user-facing
source: written
---

# fix(pdf): keep comment cards inside the view beside the page

[#1161](https://github.com/macro-inc/macro-internal/pull/1161).

## Symptom

On desktop, a PDF comment card was cut off at the viewer's right edge whenever
the Drive sidebar was open, at 1280 and 1440 px windows, or in a split, and the
viewer scrolled sideways to reach it. On dev the card ran 145 px past the edge
at 1600 px with the sidebar open, 225 px at 1440 and 255 px at 1280; with the
sidebar closed it still ran 17 px past at 1600 and 177 px at 1280.

## Root cause

`RightMarginLayout` places each card 275 px past the page's right edge, inside
the page's overlay. pdf.js's automatic zoom fits the page to the viewer's full
width less 40 px and centers it, so nothing kept room for the cards: any viewer
narrower than the page plus 275 px pushed them out of view.

## Fix

A subclass of pdf.js's viewer, `CommentColumnViewer`, keeps room for comments
on the page's right, laid out by the pure `layOutCommentColumn` whenever the
zoom, the viewer's size, the pages' sizes or the presence of comments changes.
Cards go there only when they fit beside every page, the widest included, at
the zoom the pages already have (pdf.js's automatic zoom, or the reader's
own); otherwise the comments fold into badges,
the shared `MinimizedThread` that Markdown uses in a narrow pane, whose card
opens as a popover inside the view. The viewer's right padding moves the page
left only as far as the column needs, and the automatic zoom fits the page
beside the column, so comments appearing never rezoom the page except where it
already fills a narrow pane, which shrinks by the 48 px badge column.

Whether a PDF has comments is read from the comment data (`usePdfHasThreads`)
instead of the laid-out threads, which exist only after every page has loaded;
deciding from those made a document with comments repaint smaller seconds
after it opened. A new comment keeps the first column it is laid out in until
it is posted or discarded, so a column change while typing does not remount
its composer and clear the text. `Document.tsx`'s resize rule uses the column
the layout returns, and comments that change while the viewer is hidden are
laid out once it has a width.

## How it was found

Found while verifying [#1140](https://github.com/macro-inc/macro-internal/pull/1140)
on dev with the Drive sidebar open. Measured on dev's bundle at 1280, 1440 and
1600 px with the sidebar open and closed. An independent review of the first
version of this fix found that it reserved the column whenever a thread
existed, so starting the first comment shrank the page by up to 30% and a
document with comments repainted smaller once its pages loaded; the column is
now chosen so that cannot happen. A second review found that a PDF with a
wider landscape page still pushed cards out there, that a first comment locked
into the wrong presentation, and that the resize rule depended on effect
order.

## Prevention

`comment-column.test.ts` lays comments out for the common desktop panes and
splits and checks that they end inside the viewer, that comments appearing
keep the page's zoom on every desktop pane, that a page filling its pane
shrinks by no more than the badges, that the reader's zoom decides between
cards and badges, and that a wide viewer leaves the page where it is.
Choosing cards from the viewer width alone, padding by the whole column, or
ignoring the reader's zoom each fails it, and a document with a landscape
page fails it when the column is sized from the current page.
`comment-thread-clicks.test.ts` checks that clicking a badge keeps its thread,
and `Thread.test.tsx` that a badge opened by its host shows its card exactly
while the thread is active and releases the thread when it closes.

## Prior art

- [2026-12-11 pr1114](2026-12-11-pr1114-keep-the-scroll-position-when-a-comment-is-added.md):
  the page jumped when a comment was added, which is why comments appearing
  must not rezoom the page.
- [2026-12-12 pr1140](2026-12-12-pr1140-post-comments-from-the-send-button-and-on-phones.md):
  the same margin placed the new-comment composer off screen on phones; touch
  moved to a bottom sheet.
- [2026-09-23 pr6825](2026-09-23-pr6825-open-a-minimized-margin-thread-as-a-dismissable.md):
  Markdown's minimized margin thread opens as a dismissable popover, the badge
  this fix reuses.
- [2026-09-23 pr6867](2026-09-23-pr6867-keep-the-reading-position-when-the-comment-margin.md):
  Markdown keeps the reading position when its comment margin changes the
  layout.

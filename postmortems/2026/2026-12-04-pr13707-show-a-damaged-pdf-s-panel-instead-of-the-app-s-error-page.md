---
pr: 13707
title: "fix(pdf): show a damaged PDF's panel instead of the app's error page"
date: 2026-12-04
area: "pdf"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/block-pdf/component/Block.tsx"
  - "apps/web/src/features/block-pdf/definition.ts"
  - "apps/web/src/features/block-pdf/util/parse-pdf-document.ts"
  - "apps/web/src/features/block-pdf/util/parse-pdf-document.test.ts"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/lib/core/block.ts"
  - "apps/web/src/lib/core/component/DocumentBlockContainer.tsx"
  - "apps/web/src/lib/core/component/FileDisplayFailedPanel.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13707-show-a-damaged-pdf-s-panel-instead-of-the-app-s-error-page.md"
severity: user-facing
source: written
---

# fix(pdf): show a damaged PDF's panel instead of the app's error page

[#13707](https://github.com/macro-inc/macro/pull/13707).

## Symptom

On a phone, opening a PDF that pdf.js can't read (a damaged file, or another
format named `.pdf`) from Drive's list replaced the whole app with
**Something went terribly wrong** and "Invalid PDF structure.", with only Home
and Try Again. The same file in Drive's desktop file view showed **This PDF
couldn't be displayed.** with Try again.

## Root cause

A phone opens a PDF in the PDF block (`/app/pdf/<id>`), not Drive's file
view. The block's load awaited `getDocument(...).promise` without catching
it, and `BlockLoader` rethrows a load that throws into its async read, so
pdf.js's `InvalidPDFException` reached the app's root error boundary. Load
failures the block expected (missing, unauthorized, pending, failed previews)
were all returned as load errors; a file's unreadable bytes had no answer.

## Fix

`parsePdfDocument` turns pdf.js's rejection into a new `UNREADABLE` load
error (and ends the failed task). `DocumentBlockContainer` shows the panel
Drive's file view uses, now shared as `FileDisplayFailedPanel`, under the
phone header on touch; Try again re-runs the load.

## How it was found

A dev check of failed-preview work opened a damaged PDF fixture from Drive's
list on a phone.

## Prevention

`parse-pdf-document.test.ts` checks that a rejected parse answers
`UNREADABLE` instead of throwing, records the reason on the span and ends the
task. The files agent guide describes the panel in both views.

## Prior art

- [#12804](https://github.com/macro-inc/macro/pull/12804)
  (`2026-12-01-pr12804-say-a-preview-isn-t-ready-and-offer-the-word.md`):
  gave the block container its pending panel, the same route for an expected
  load failure.

Pattern: a block load that awaits a parser must turn the parser's rejection
into a load error; `BlockLoader` treats a thrown load as an app failure.

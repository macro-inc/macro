---
pr: 13738
title: "fix(drive): offer Download on a PDF that can't be displayed"
date: 2026-12-04
area: "drive"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/drive.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-pdf/component/Block.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/features/drive-view/views/PdfDetail.tsx"
  - "apps/web/src/lib/core/component/DocumentBlockContainer.tsx"
  - "apps/web/src/lib/core/component/FileDisplayFailedDownload.tsx"
  - "apps/web/src/lib/core/component/FileDisplayFailedPanel.tsx"
  - "apps/web/src/lib/core/component/FileDownload/browser-test/download.browser.e2e.ts"
  - "apps/web/src/lib/core/component/FileDownload/browser-test/main.tsx"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13738-offer-download-on-a-pdf-that-can-t-be-displayed.md"
severity: user-facing
source: written
---

# fix(drive): offer Download on a PDF that can't be displayed

[#13738](https://github.com/macro-inc/macro/pull/13738).

## Symptom

A PDF whose viewer couldn't read it (a damaged file, or another format named
`.pdf`) showed "This PDF couldn’t be displayed." with only Try again, in
Drive's file view and in the PDF block a phone opens. The file couldn't be
saved from there: the phone title menu has no Download, the desktop header
shows only Share, and Drive's row menu leaves PDFs out.

## Root cause

The failed panel had only Try again. Every other way to download a PDF goes
through its open viewer, which bakes markup and comments into the file, so
Drive's row menu leaves PDFs out on purpose. A PDF the viewer can't open had
no way out. A Word file Macro can't preview already offers Download in its
panel.

## Fix

The failed panel can offer Download, and the PDF block and Drive's PDF view
opt in. It picks its source from the document's metadata, as Drive's row
menu does. A `.docx` (which opens through its PDF conversion when the Word
editor is off) is rebuilt from its stored parts. Any other file downloads as
stored. Neither needs the viewer.

## How it was found

The dev check of #13707 opened a damaged PDF on a phone and found no way to
save it from the panel or the title menu.

## Prevention

The backend-free download browser test renders the failed panel on desktop,
tablet and phone. It checks that Download saves a damaged PDF's stored bytes
at its current version under its name. It also checks that a `.docx`
previewed as a PDF downloads its rebuilt parts as `.docx` without asking for
the stored conversion. An independent review caught that a first version
would have saved the conversion under a `.docx` name.

## Prior art

- [#13707](https://github.com/macro-inc/macro/pull/13707) postmortems/2026/2026-12-04-pr13707-show-a-damaged-pdf-s-panel-instead-of-the-app-s-error-page.md: added this panel to the PDF block in place of the app's error page. This change adds the panel's Download.
- [#13644](https://github.com/macro-inc/macro/pull/13644) postmortems/2026/2026-12-04-pr13644-say-why-the-word-editor-s-download-failed.md: the Word download this panel uses for a `.docx`, with its failure messages.

---
pr: 13745
title: "fix(drive): keep a file's name and menu above its unavailable panel on desktop"
date: 2026-12-04
area: "drive"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/drive.mdx"
  - "apps/web/src/lib/core/component/DocumentBlockContainer.test.tsx"
  - "apps/web/src/lib/core/component/PreviewUnavailable.tsx"
  - "apps/web/src/lib/core/component/views/mobile/preview-unavailable.tsx"
  - "apps/web/src/lib/core/component/views/preview-unavailable-header.tsx"
  - "apps/web/src/lib/core/component/views/shared/preview-unavailable-parts.ts"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13745-keep-a-file-s-name-and-menu-above-its-unavailable-panel-on-desktop.md"
severity: user-facing
source: written
---

# fix(drive): keep a file's name and menu above its unavailable panel on desktop

[#13745](https://github.com/macro-inc/macro/pull/13745).

## Symptom

On a computer, a password-protected or damaged Word document opened in the
Word editor showed **Can't preview this file** with nothing in the split's
title: no name and no File menu, so it couldn't be renamed, shared, moved or
deleted from there. A phone showed its header over the same panel.

## Root cause

A block draws its desktop header from inside its own content.
`DocumentBlockContainer` replaces that content with the pending, failed or
unreadable panel, so the header went with it. `PreviewUnavailable` added the
phone header on touch and assumed desktop kept the split's own header, but
that header is filled only by the block it replaced.

## Fix

`PreviewUnavailable` adds a desktop header beside the panel: the file's name
and its menu (Share, Rename, Move, Delete) in the split's title, read from the
metadata and access queries as the phone header does. A file nested in
another block shows the panel alone, so a failed card in a document never
takes over the document's title and menu.

## How it was found

A dev check of the Word editor's failed panel on desktop, after the panel
moved into the Word editor in #13591.

## Prevention

The panel's wrapper now owns the header on both platforms, so a block's panel
no longer depends on the block's own header to name the file. A review of the
first version caught the nested case: a card in a document would have written
its name and menu into the document's title, the way the phone header already
did on touch.

## Prior art

- [#13591](https://github.com/macro-inc/macro/pull/13591) postmortems/2026/2026-12-04-pr13591-show-why-a-word-file-can-t-open-instead-of-waiting-forever.md: moved the failed panel into the Word editor, where its header went missing on desktop.
- [#13707](https://github.com/macro-inc/macro/pull/13707) postmortems/2026/2026-12-04-pr13707-show-a-damaged-pdf-s-panel-instead-of-the-app-s-error-page.md: put the PDF block's unreadable panel under the phone header through the same wrapper.

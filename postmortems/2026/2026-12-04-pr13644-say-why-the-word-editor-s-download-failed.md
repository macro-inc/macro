---
pr: 13644
title: "fix(write): say why the Word editor's download failed instead of \"Resource not found\""
date: 2026-12-04
area: "write"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-write/DocxBlock.tsx"
  - "apps/web/src/features/block-write/primitives/create-docx-download.test.ts"
  - "apps/web/src/features/block-write/primitives/create-docx-download.ts"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
  - "postmortems/2026/2026-12-04-pr13644-say-why-the-word-editor-s-download-failed.md"
severity: user-facing
source: written
---

# fix(write): say why the Word editor's download failed instead of "Resource not found"

[#13644](https://github.com/macro-inc/macro/pull/13644), merged 2026-12-04.

## Symptom

In the Word editor, **Download** for an older Word document with neither its
stored parts nor its original showed a toast reading only "Resource not
found".

## Root cause

`createDocxDownload` passed any failure to the editor's general error
reporter, which toasts `error.message`. The export answers 404 for such a
document, and the storage client's message for a 404 is "Resource not found".

## Fix

The download reports why it failed (the export's 404, its 409 while parts
are still extracted, or anything else) and the editor shows **Unable to
download file** with a translated line for that reason: the preview's "The
original file is no longer available. Upload it again." for the 404. Only
unexpected failures are recorded on telemetry.

## How it was found

A dev check of the change that keeps Word originals (#13431), on an older
Word document.

## Prevention

`create-docx-download.test.ts` checks the reason reported for a failed save,
the export's 404 and its 409.

## Prior art

- [#9042](https://github.com/macro-inc/macro/pull/9042)
  (`2026-10-28-pr9042-move-download-into-the-document-menu.md`): moved the
  editor's download into the document menu, where this failure surfaced.
- [#7447](https://github.com/macro-inc/macro/pull/7447)
  (`2026-10-04-pr7447-download-the-uploaded-docx-before-seeding.md`): the
  export download the editor shares.

Pattern: the Word editor reported storage errors with their raw message
rather than in the words the rest of the app uses.

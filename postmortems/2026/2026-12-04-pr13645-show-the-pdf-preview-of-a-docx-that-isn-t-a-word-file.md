---
pr: 13645
title: "fix(write): show the PDF preview of a .docx that isn't a Word file"
date: 2026-12-04
area: "write"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/block-write/DocxBlock.tsx"
  - "apps/web/src/features/block-write/core/word-package.ts"
  - "apps/web/src/features/block-write/queries/docx-document.ts"
  - "apps/web/src/features/block-write/queries/docx-session.test.ts"
  - "apps/web/src/features/block-write/queries/docx-session.ts"
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/features/drive-view/views/PdfDetail.tsx"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13645-show-the-pdf-preview-of-a-docx-that-isn-t-a-word-file.md"
severity: user-facing
source: written
---

# fix(write): show the PDF preview of a .docx that isn't a Word file

[#13645](https://github.com/macro-inc/macro/pull/13645), merged 2026-12-04.

## Symptom

With the Word editor on, a legacy `.doc` or a PDF uploaded as `.docx` had a
PDF preview, but opening it (a Drive row, a link) showed "Unable to open this
document." in the editor, with nothing to do next.

## Root cause

Such an upload has no Word parts, so the export serves its kept original.
The editor's session seeded the collaborative document from whatever the
export returned, and building the seed from bytes that aren't a Word package
threw. The `write` block opens every `.docx` while the flag is on, and nothing
before the seed looks at what the file is.

## Fix

The session checks that the original is a Word package (a zip whose
directory holds `[Content_Types].xml` and `word/` parts) before seeding it.
When it isn't, the session ends in a `not-word` state and the block shows
the file's PDF preview (`PdfDetail`) under the Word header, counting no
second open. The original's wait span records `docx.original.word_package`.

## How it was found

A dev check of the change that keeps Word originals (#13431): a real `.doc`
renamed `.docx`, opened from its Drive row.

## Prevention

`docx-session.test.ts` checks that a legacy `.doc`, a PDF and a spreadsheet
end in `not-word` without seeding or connecting, and that a Word package
still opens for a reader. `FileDetail.test.tsx` checks that a gate whose host
already counted the open counts none.

## Prior art

- [#13591](https://github.com/macro-inc/macro/pull/13591)
  (`2026-12-04-pr13591-show-why-a-word-file-can-t-open-instead-of-waiting-forever.md`):
  the editor's load shows the failed panel for content marked `failed`; this
  file converted, so it isn't marked.
- [#7443](https://github.com/macro-inc/macro/pull/7443)
  (`2026-10-03-pr7443-open-uploaded-docx-files-again.md`) and
  [#8372](https://github.com/macro-inc/macro/pull/8372)
  (`2026-10-21-pr8372-wait-for-upload-extraction-before-opening.md`): the
  editor's open path through the export.

Pattern: the Word open path trusted the `.docx` name; what the file is shows
only in its bytes.

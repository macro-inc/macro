---
pr: 13591
title: "fix(write): show why a Word file can't open instead of waiting forever"
date: 2026-12-04
area: "write"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/block-write/definition.test.ts"
  - "apps/web/src/features/block-write/definition.ts"
  - "apps/web/src/lib/queries/storage/document-location.test.ts"
  - "apps/web/src/lib/queries/storage/document-location.ts"
  - "apps/web/src/lib/queries/storage/document-metadata.ts"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13591-show-why-a-word-file-can-t-open-instead-of-waiting-forever.md"
severity: user-facing
source: written
---

# fix(write): show why a Word file can't open instead of waiting forever

[#13591](https://github.com/macro-inc/macro/pull/13591), merged YYYY-MM-DD.

## Symptom

With the Word editor on, a password-protected `.docx` opened at
`/app/write/<id>` said "This document is still processing. Try opening it
again shortly." forever (console: missing package part
`[Content_Types].xml`), and a damaged one said "Unable to open this
document.". Neither offered the file. Its preview showed **Can't preview
this file** with the reason and **Download**.

## Root cause

The `write` block's load read only the file's open context (metadata and
sync authorization), never its content state, so a document whose content
is `failed` still mounted the editor. The editor waits for Word parts
through the export, and an unreadable upload never gets any. The location
read the PDF load uses would not have been enough alone:
`fetchDocumentLocation` goes through a 5-minute query `staleTime` and the
storage client's own 14-minute `cache()` on `getDocumentLocation`. A
`pending` answer from an earlier open would then hide the later `failed`
one.

## Fix

The load reads the location in parallel with its open context through a new
`fetchCurrentDocumentLocation`. That is one request past both caches, with
no retry, and it seeds the location the failed panel reads. It returns
`FAILED` when the content is failed with a reason, so `DocumentBlockContainer`
shows `PreviewFailedPanel`, as the PDF block does. It also seeds the
document's metadata query from the open context, so the panel shows
**Download** with it instead of after another metadata request. Access errors still win.
The context and location reads get `file.context` and `file.location` spans
with the state and failure reason.

## How it was found

A dev check of the failed-preview work found it: an encrypted upload, opened
with the Word editor flag on, never left the processing message.

## Prevention

`definition.test.ts` covers the editor's load:

- failed with a reason returns `FAILED`;
- pending, failed without a reason, and a location error still open the
  editor;
- an access error wins;
- a failed load leaves the metadata the panel's Download reads.

`document-location.test.ts` checks that the fresh read returns a failure
past a cached `pending` answer and seeds it for the panel. Nothing checks
in general that a block's load reads its content state; each block decides
that itself.

## Prior art

- [#12804](https://github.com/macro-inc/macro/pull/12804)
  (`2026-12-01-pr12804-say-a-preview-isn-t-ready-and-offer-the-word.md`): the
  PDF load maps the location's state to the pending panel; the Word editor's
  load now decides from the same state.
- [#8372](https://github.com/macro-inc/macro/pull/8372)
  (`2026-10-21-pr8372-wait-for-upload-extraction-before-opening.md`): the
  export answers 409 while parts are missing, which the editor shows as
  "still processing"; the export can't tell a failed upload from a pending
  one.
- [#7443](https://github.com/macro-inc/macro/pull/7443)
  (`2026-10-03-pr7443-open-uploaded-docx-files-again.md`): moved the `write`
  load to the file open context, which carries no content state.

Pattern: the Word open path decided from partial or cached state (the open
context, the export, a cached location) rather than the document's current
content state.

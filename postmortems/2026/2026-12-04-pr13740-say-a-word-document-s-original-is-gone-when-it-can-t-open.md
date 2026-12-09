---
pr: 13740
title: "fix(write): say a Word document's original is gone when it can't open"
date: 2026-12-04
area: "write"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/drive.mdx"
  - "apps/web/src/features/block-write/queries/docx-session.test.ts"
  - "apps/web/src/features/block-write/queries/docx-session.ts"
  - "docs/agent-guide/documents.md"
  - "postmortems/2026/2026-12-04-pr13740-say-a-word-document-s-original-is-gone-when-it-can-t-open.md"
severity: user-facing
source: written
---

# fix(write): say a Word document's original is gone when it can't open

[#13740](https://github.com/macro-inc/macro/pull/13740).

## Symptom

Opening a Word document whose stored original no longer exists ended at a red
"Unable to open this document." with no reason. The same document's Download
said "The original file is no longer available. Upload it again."

## Root cause

The Word session turned every failed open into "Unable to open this
document.", except a 409 still-processing answer. A document uploaded before
originals were kept has neither parts nor an original once the upload bucket
expires it, and the export answers 404 (`NOT_FOUND`). The download learned to
say so in #13644; the open didn't.

## Fix

The session gives "The original file is no longer available. Upload it
again." when the original's export answers `NOT_FOUND`, beside the existing
still-processing message. Any other failure still says "Unable to open this
document."

## How it was found

A dev check of a test account's older Word document found the two messages
disagreeing. Its failed opens on dev recorded `docx.original.wait` failing
with `ThrownResultError` "Resource not found".

## Prevention

Session tests open a document whose original's download answers
`NOT_FOUND`, `CONFLICT` and a server error, and check each message. The
`NOT_FOUND` case fails without the change.

## Prior art

- [#13644](https://github.com/macro-inc/macro/pull/13644) postmortems/2026/2026-12-04-pr13644-say-why-the-word-editor-s-download-failed.md: gave the Word download this message for the same 404. This change gives the open the same answer.
- [#13721](https://github.com/macro-inc/macro/pull/13721) postmortems/2026/2026-12-04-pr13721-try-a-word-file-s-open-again-after-a-dropped-connection.md: retries the same open after a dropped connection; a 404 is an answer and still fails at once.

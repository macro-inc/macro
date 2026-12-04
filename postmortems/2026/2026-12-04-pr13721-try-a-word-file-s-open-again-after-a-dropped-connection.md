---
pr: 13721
title: "fix(write): try a Word file's open again after a dropped connection"
date: 2026-12-04
area: "write"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/block-write/queries/docx-document.test.ts"
  - "apps/web/src/features/block-write/queries/docx-document.ts"
  - "apps/web/src/features/block-write/queries/docx-original.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/downloadExportedDocument.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/downloadExportedDocument.ts"
  - "docs/agent-guide/documents.md"
  - "postmortems/2026/2026-12-04-pr13721-try-a-word-file-s-open-again-after-a-dropped-connection.md"
severity: user-facing
source: written
---

# fix(write): try a Word file's open again after a dropped connection

[#13721](https://github.com/macro-inc/macro/pull/13721).

## Symptom

Opening a `.docx` in the Word editor sometimes ended at a red "Unable to open
this document." with nothing to press. Opening the same file again worked.

## Root cause

The original download's TanStack retry policy accepted only the 409 "still
processing" answer, written to fail fast on refusals. A request that got no
response at all (`fetch` throwing `Failed to fetch` when the connection
dropped) was treated like a refusal. The session's load then ended in its
error state. The sync service's exists check gave up the same way. The
presigned download's failure was a plain `Error`, so its error codes were lost
and a dropped connection there couldn't be told apart from a refusal.

## Fix

The original download and the exists check each retry a response-free
network failure twice, a second apart. The download stays inside its existing
30 second wait and counts these retries apart from processing waits. The
presigned download throws a `ThrownResultError` that keeps `fetchPresigned`'s
codes under the same message.

## How it was found

A dev check opened the same file 25 times and it failed once. The failed
open's `docx.original.wait` span on dev recorded `outcome: failed` with
"Network error occurred" and `retry_count: 0`. Its export request failed with
`Failed to fetch` in the same instant as every other in-flight request from
that machine's browsers, which points to a dropped connection. Failing the
first export request in the page reproduced it every time.

## Prevention

Unit tests cover the download and the exists check: each retries after a
dropped connection, including after processing waits, stops after two
retries, and fails at once on an answered error. They fail without the
change. `docx.original.wait` records `docx.export.dropped_count`, and a new
`docx.sync.exists` span records `docx.sync.retry_count`, so a trace shows
dropped attempts directly.

## Prior art

- [#8372](https://github.com/macro-inc/macro/pull/8372) postmortems/2026/2026-10-21-pr8372-wait-for-upload-extraction-before-opening.md: added the bounded retry for processing responses only. This change extends that policy to response-free failures and keeps refusals failing fast.
- [#13645](https://github.com/macro-inc/macro/pull/13645) postmortems/2026/2026-12-04-pr13645-show-the-pdf-preview-of-a-docx-that-isn-t-a-word-file.md: routed a non-Word `.docx` through the same original download to its PDF preview, which is where the failure was first seen.
- [#7447](https://github.com/macro-inc/macro/pull/7447) postmortems/2026/2026-10-04-pr7447-download-the-uploaded-docx-before-seeding.md: the presigned download step whose error now keeps its codes.

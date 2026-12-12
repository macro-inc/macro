---
pr: 1310
title: "fix(search): index documents whose stored file is gone by name"
date: 2026-12-12
area: "search"
crates:
  - "s3_client"
  - "search_processing_service"
  - "sqs_client"
paths:
  - "crates/aws/s3_client/src/get.rs"
  - "crates/aws/s3_client/src/lib.rs"
  - "crates/aws/sqs_client/src/search/document.rs"
  - "postmortems/2026/2026-12-12-pr1310-index-documents-whose-stored-file-is-gone-by-name.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/outbound/source/test.rs"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: written
---

# fix(search): index documents whose stored file is gone by name

[#1310](https://github.com/macro-inc/macro-internal/pull/1310).

## Symptom

Documents the app lists could not be found by their name. The missing-documents job from #1131 queued their full index, and each one failed, retried and dead-lettered. In production every such failure is a Word document whose converted PDF was never written. Two receives each make most of the search event DLQ's traffic.

## Root cause

- A full index read the document's stored file with `S3::get`, which turns `NoSuchKey` into an error like any other. The event failed, was retried and dead-lettered, and the document got no search entry. Every later repair (a rename, a property edit, the missing-documents job) queued the same failing index.
- The indexer reads the key the app serves: a PDF's first version, a Word document's converted PDF or live copy, and any other file's latest version. So the object was really gone for the app too (its location call answers 410), not a wrong key.
- The documents backfill and the missing-documents job queued a Word document as `Pdf` with version `converted`. The live upload event sends `Docx`, and the raw path reads a Word document's live copy only for `Docx`. A backfilled Word document with a live copy was indexed from its converted PDF, and with a name-only fallback it would have fallen to its name.

## Fix

- `S3::get_if_present` answers `None` for `NoSuchKey`. Its span and error leave out the key, which names the owner.
- A full index whose stored file is missing indexes the document by name only and keeps its chunks. It records `outcome` `file_missing` on its span and logs a warning with the document id only. Any other storage error still fails the event.
- Backfill messages for a Word document carry `Docx` with version `converted`, as the live upload does.
- An index rebuild that reads a note's stored file only because lexical failed still fails with lexical's error when that file is gone, so the parse is retried.

## How it was found

The dev run of the missing-documents job (#1131). Its second dry run still counted the documents the real run had queued, and the error logs showed `NoSuchKey`. Production error logs for the same service showed only converted-PDF misses.

## Prevention

- Tests cover a missing PDF version and a missing converted PDF (name-only parent, no chunk delete), a note whose sync service holds no copy and whose file is gone, a rebuild whose parse failed and whose file is gone (retried), and storage errors that are not `NoSuchKey` (`AccessDenied`, `NoSuchBucket`, throttling: still errors, index untouched).
- A test pins the backfill's Word message to the live upload's shape.
- A test indexes a Word document by name while its converted PDF is missing, then sends the upload's message once the PDF exists, and gets its pages: a later conversion re-indexes it through the existing upload path.
- The `file_missing` outcome and warning keep these documents countable after they stop failing.

## Prior art

- [#1131](https://github.com/macro-inc/macro-internal/pull/1131): repaired documents whose first index never landed and indexed documents with no text by name. Its repair queued these documents, and only an empty stored file was covered, not a missing one.
- [#8419](https://github.com/macro-inc/macro/pull/8419): an unreadable PDF is indexed by name instead of retried. It is the same treatment of a permanent per-file failure, and the source of the served-version rule this fix keeps.
- [#10116](https://github.com/macro-inc/macro/pull/10116): non-UTF-8 text files are indexed by name instead of dropped after retries.
- [#11413](https://github.com/macro-inc/macro/pull/11413): a source that is gone ends its event instead of retrying into the DLQ. Here the row is live, so the document still gets a name entry.
- [#7890](https://github.com/macro-inc/macro/pull/7890): a stored-file key built wrong made reads fail. That is why this fix first checks the key against the one the app serves.
- [#11435](https://github.com/macro-inc/macro/pull/11435): fall back only on the specific not-found answer and let other errors retry. Only `NoSuchKey` is treated as missing here.

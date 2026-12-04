---
pr: 8419
title: "fix(search): index unreadable PDFs by name instead of retrying them"
date: 2026-10-30
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/parsers/pdf.rs"
  - "services/search_processing_service/src/parsers/pdf/test.rs"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): index unreadable PDFs by name instead of retrying them

[#8419](https://github.com/macro-inc/macro/pull/8419), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

pdfium cannot open a password-protected, corrupt, or unsupported PDF, and it fails the same way on every attempt. The search Kafka consumer treated those failures like transient ones. It retried each event three times, with 1s and 2s backoff and a WARN for each retry. Then it dropped the event without indexing anything and logged "dropping document event after processing retries were exhausted" at ERROR (`kafka_consumer/document.rs:229`).

Datadog, 7 days to 2026-10-21, all from `cloud-storage-cluster-prod` ([logs](https://us5.datadoghq.com/logs?query=service%3Asearch-processing-service%20status%3Aerror%20%40filename%3A%22services%2Fsearch_processing_service%2Fsrc%2Finbound%2Fkafka_consumer%2Fdocument.rs%22&from_ts=1791934200000&to_ts=1792539000000&live=false)):

| Dropped event cause | Count |
| --- | --- |
| `PdfiumLibraryInternalError(PasswordError)` | 5,499 |
| `PdfiumLibraryInternalError(FormatError)` | 458 |
| `PdfiumLibraryInternalError(SecurityError)` | 6 |

Why these are expected: users upload password-protected PDFs, and the indexer has no password. A corrupt file or one pdfium doesn't support stays that way. [#7902](https://github.com/macro-inc/macro/pull/7902) made the same call for these three pdfium errors in document-text-extractor.

Indexing an unreadable file by name deletes the text indexed before, so the indexer must only do it for the file the document actually shows. Messages for one document are not ordered end to end: the S3 upload relay is an async Lambda with retries, a Kafka rebalance does not drain the previous owner's workers, and the SQS backfill queue is a standard queue. A PDF is served from its first version, but the indexer read whichever version a message named, so a message for another version (the bytes of an API save, or a late delivery) could wipe the served file's text.

## Fix

- `parsers/pdf.rs`: `parse_pdf_pages` returns `Ok(None)` for pdfium's `PasswordError`, `FormatError`, and `SecurityError`, and logs them at WARN. Any other pdfium failure, including failing to bind the library, is still an `Err`.
- `process/document/raw_document.rs`: a PDF or converted DOCX that pdfium cannot open is indexed by name only, so it is still findable and is not retried. Text indexed from an earlier version is dropped. This reuses the path for unreadable designs, renamed from `update_search_with_unreadable_design` to `update_search_with_unreadable_file`.
- `process/document/raw_document.rs`: `indexed_version_id` indexes a PDF only from the version `get_document_version_id` serves (its first instance), the same lookup document-storage-service uses to serve it. A message naming any other version is skipped before S3 or OpenSearch is touched. A DOCX still reads its converted PDF, and every other file keeps the latest-version check.
- This is a behavior change: these files used to be left out of the index, and they now appear in search by name.
- `README.md`: the Kafka delivery contract says per-entity order holds only within one consumer, and the rollout steps give the right attempt count (three, not five).
- Tests: a hand-built PDF encrypted with a user password (pdfium reports `PasswordError`) and non-PDF bytes (`FormatError`) both parse as unreadable, and the existing `fixtures/example.pdf` still parses into pages. Against the `basic_versioned_document` fixture (a PDF uploaded, then saved), a table test checks which S3 key each message reads, and two tests run `update_search_with_raw_document` against a local fake S3 and OpenSearch: a message for the saved version makes no requests, and an unreadable served PDF is replaced by a name-only parent doc.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

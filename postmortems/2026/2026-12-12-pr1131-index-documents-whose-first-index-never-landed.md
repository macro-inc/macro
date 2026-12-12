---
pr: 1131
title: "fix(search): index documents whose first index never landed"
date: 2026-12-12
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - ".sqlx/query-268988b3f210388c19fba886ad175714c744d9491fa07962c34d382894f61e18.json"
  - ".sqlx/query-9b92f2593baf51ad7cab99c4c5deee12f4708e7058b22accc34dc79f77d2567f.json"
  - "crates/clients/vendors/opensearch_client/src/document.rs"
  - "crates/clients/vendors/opensearch_client/src/document_presence.rs"
  - "crates/clients/vendors/opensearch_client/src/document_presence/test.rs"
  - "crates/clients/vendors/opensearch_client/src/error.rs"
  - "crates/clients/vendors/opensearch_client/src/lib.rs"
  - "crates/clients/vendors/opensearch_client/src/upsert/document.rs"
  - "docs/runbooks/search-freshness.md"
  - "postmortems/2026/2026-12-12-pr1131-index-documents-whose-first-index-never-landed.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/fixtures/api_created_empty_task.sql"
  - "services/search_processing_service/src/api/context.rs"
  - "services/search_processing_service/src/api/internal/backfill.rs"
  - "services/search_processing_service/src/domain/missing_document_repair.rs"
  - "services/search_processing_service/src/domain/missing_document_repair/test.rs"
  - "services/search_processing_service/src/domain/mod.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/context.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/document.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/property.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/main.rs"
  - "services/search_processing_service/src/outbound/missing_document_repair.rs"
  - "services/search_processing_service/src/outbound/missing_document_repair/test.rs"
  - "services/search_processing_service/src/outbound/mod.rs"
  - "services/search_processing_service/src/outbound/source.rs"
  - "services/search_processing_service/src/process/document.rs"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: written
---

# fix(search): index documents whose first index never landed

[#1131](https://github.com/macro-inc/macro-internal/pull/1131).

## Symptom

A user's own PDF did not show up when they searched its name. It had no parent document and no chunks in the documents index. A production sample of live PDF and DOCX files found about 0.4% in the same state.

## Root cause

When a document's first index never lands (an upload event lost, or an index that failed before the current retries), nothing later adds it:

- A PDF is indexed only from the version it is served from (#8419), so a new version's event was skipped as "names a version search does not index".
- A rename (`update_document_metadata`) or property edit (`update_document_properties`) on a missing parent got `document_missing_exception` and changed nothing. #11476 made the property case visible as a no-op but left it unrepaired.
- No job compared the database with the index.
- A full index that found no text to write (an empty stored file, as for a task created through the API and never opened) wrote nothing at all, so such a document could never be found by name.

## Fix

- A rename or property edit that finds no parent queues a full index on the search event queue, the documents backfill's lane, behind the backfill cap. It skips documents created in the last 15 minutes.
- A PDF version event for a PDF with no parent indexes the served version inline.
- A full index with no text to write indexes the document by name only, like a canvas, so a repair of it converges.
- `POST /internal/backfill/missing-documents` walks the live documents on the replica in id order and asks the index which of each page it holds. It queues full indexes of the rest. It is a dry run by default, paced on both the walk and the queueing, and resumable.

## How it was found

A user report. The document was missing from the dev index. Dev counts of live documents against the index's parent ids, and a sample of production compared with the production index, showed it was not a one-off.

## Prevention

- Tests cover the repair job's dry run, queueing, resume, pacing, refused messages and failed index reads.
- Tests cover the live documents page and the full-index lookup against Postgres.
- Tests cover a rename's and a property edit's `NotIndexed` path, and a new PDF version of an unindexed PDF.
- A test drives an API-created empty task through an edit, its full index and a second edit: it gets a name-only parent, and the second edit queues nothing. Other tests cover stored content with no text and repairs whose queue or index fails.
- `search.document_repair` spans show every live repair by trigger and outcome. The job's dry run gives the remaining count.

## Prior art

- [#8419](https://github.com/macro-inc/macro/pull/8419): indexes a PDF only from the version it is served from, which made a new version's event unable to add a missing PDF.
- [#11476](https://github.com/macro-inc/macro/pull/11476): counted property writes on a missing parent as no-ops instead of indexed. It made them visible but did not repair them.
- [#11389](https://github.com/macro-inc/macro/pull/11389): replays refused index writes later instead of dropping them. That covers writes that fail, not writes that never ran.
- [#12735](https://github.com/macro-inc/macro/pull/12735): a time window for the properties backfill, a bounded way to recover lost events. This job is the unbounded counterpart for documents.
- [#11522](https://github.com/macro-inc/macro/pull/11522) and [#578](https://github.com/macro-inc/macro-internal/pull/578): page-based repair jobs with a default dry run and sampled ids per page, the template this job follows.
- [#3426](https://github.com/macro-inc/macro/pull/3426): the documents backfill must tolerate unknown file types. The full-index lookup skips them the same way.

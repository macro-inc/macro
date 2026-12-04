---
pr: 11281
title: "fix(search): remove a moved email message's copies under its old threads"
date: 2026-11-18
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "crates/opensearch_client/src/delete/email.rs"
  - "crates/opensearch_client/src/delete/email/test.rs"
  - "crates/opensearch_client/src/email.rs"
  - "crates/opensearch_client/src/error.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/process/email/upsert.rs"
  - "services/search_processing_service/src/process/email/upsert/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): remove a moved email message's copies under its old threads

[#11281](https://github.com/macro-inc/macro/pull/11281), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Email search documents are keyed `{thread_id}:{message_id}`. When a message moves to another thread, indexing it again writes a document under the new thread and leaves the old one, so the message can be found twice, once under a thread it no longer belongs to. The old copy went away only if the message was later trashed, marked spam or deleted, since those deletes match on `message_id`.

A message keeps its id and changes threads before it is sent from Macro: a draft saved into another thread, a draft sent from another inbox (the send attempt moves it at admission), or a send that completes and joins the provider's existing conversation (`reconcile_sent_thread`).

## Fix

- An `email.message_sent` whose origin is a Macro send (`UserAction`) maps to `UpsertSentMessage`. It indexes the message under its current thread, as before, then deletes its documents under every other thread with one delete-by-query: a term on `message_id` excluding the current `entity_id`, both keyword fields.
- A sent message synced from the provider (`ProviderSync`) is a new row that was never indexed elsewhere, so it keeps the plain upsert. Those are most `message_sent` events, so the extra query runs only at the rate people send from Macro.
- The new copy is written first. No refresh is forced. If a copy changes during the delete, the index is refreshed and the delete runs once more, the same recheck the single-message delete uses; a copy that still conflicts fails the event so it is retried.
- One query per send is used instead of a delete by id because a draft saved into another thread leaves a copy under a thread the send itself never sees.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

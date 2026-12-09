---
pr: 12491
title: "fix(search): drop the removed owner from the email reindex actions in a consumer test"
date: 2026-11-30
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: enriched
---

# fix(search): drop the removed owner from the email reindex actions in a consumer test

[#12491](https://github.com/macro-inc/macro/pull/12491), merged 2026-11-30.

## Symptom

The main Cloud Storage test job failed to compile.

## Root cause

The Kafka consumer test still constructed `ReindexThread` and `ReindexThreads` with an `owner` field that the action types no longer had.

## Fix

Drop the obsolete fields from the expected actions in `search_processing_service/src/inbound/kafka_consumer/test.rs`. The test now matches the actions that derive ownership from the thread link.

## How it was found

Main CI reported the compilation failure after the two changes merged.

## Prevention

`a_resync_label_event_reindexes_the_thread_the_request_did` now asserts the current reindex action shape.

## Prior art

- [#12063](https://github.com/macro-inc/macro/pull/12063): Added the affected Kafka consumer test.
- [#12088](https://github.com/macro-inc/macro/pull/12088): Removed the owner field from email reindex actions.

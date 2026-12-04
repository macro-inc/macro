---
pr: 11777
title: "fix(work-feed): recompute live feed entries from the primary"
date: 2026-11-22
area: "work-feed"
crates:
  - "attention_feed"
  - "document_storage_service"
  - "graphql_notification_inbox"
  - "graphql_work_feed"
  - "notification_inbox"
  - "soup"
  - "work_feed"
paths:
  - "crates/attention_feed/AGENTS.md"
  - "crates/attention_feed/src/domain/models.rs"
  - "crates/attention_feed/src/domain/models/test.rs"
  - "crates/attention_feed/src/domain/reader.rs"
  - "crates/attention_feed/src/domain/reader/test.rs"
  - "crates/attention_feed/src/outbound/soup.rs"
  - "crates/attention_feed/src/outbound/soup/test.rs"
  - "crates/attention_feed/src/test_support.rs"
  - "crates/graphql_notification_inbox/src/mutations.rs"
  - "crates/graphql_work_feed/src/mutations.rs"
  - "crates/notification_inbox/src/domain/service.rs"
  - "crates/notification_inbox/src/domain/service/test.rs"
  - "crates/notification_inbox/src/domain/service/unread.rs"
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/outbound/pg_soup_repo/attention.rs"
  - "crates/soup/src/outbound/pg_soup_repo/attention/own_work_latest.sql"
  - "crates/soup/src/outbound/pg_soup_repo/attention/own_work_latest_only.sql"
  - "crates/soup/src/outbound/pg_soup_repo/attention/pending_only_thread.sql"
  - "crates/soup/src/outbound/pg_soup_repo/attention/query.sql"
  - "crates/soup/src/outbound/pg_soup_repo/attention/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/candidate_gates.rs"
  - "crates/soup/src/outbound/pg_soup_repo/notified.rs"
  - "crates/work_feed/src/domain/service.rs"
  - "crates/work_feed/src/domain/service/test.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(work-feed): recompute live feed entries from the primary

[#11777](https://github.com/macro-inc/macro/pull/11777), merged 2026-11-22.

## Symptom

A live Home or inbox update could overwrite a freshly applied channel rename or membership change with old data.

## Root cause

Feed entries were recomputed from the read replica, then applied over Soup patches hydrated from the primary.

## Fix

Use `CandidateRead::Committed` for feed recomputes and affected single-row actions. Configure primary reads through `SoupCandidateSource::with_committed_reads` and retain replica reads for ordinary pages and counts.

## How it was found

The PR body records reproducing stale overwrite on a local stack with two seconds of replica lag.

## Prevention

Add feed reader and Soup source tests for selecting the intended store.

## Prior art

None found.

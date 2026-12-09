---
pr: 5437
title: "fix(search): a zeroed message date no longer drops its whole email thread"
date: 2026-08-05
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "crates/opensearch_client/src/date_format.rs"
  - "crates/opensearch_client/src/date_format/test.rs"
  - "services/search_processing_service/src/process/email/upsert.rs"
severity: user-facing
source: enriched
---

# fix(search): a zeroed message date no longer drops its whole email thread

[#5437](https://github.com/macro-inc/macro/pull/5437), merged 2026-08-05.

## Symptom

An email backfill event could exhaust retries and leave a whole thread unindexed when a
message had a zero or old date.

## Root cause

`EpochMillis::new` rejected timestamps before 2000, and email indexing propagated the
error for an individual row to the entire batch.

## Fix

`crates/opensearch_client/src/date_format.rs` accepts historical timestamps and exposes
`EpochMillis::plausible`.
`services/search_processing_service/src/process/email/upsert.rs` treats rejected dates
as absent and continues indexing the thread.

## How it was found

Production logs recorded timestamp validation failures and retry exhaustion for
`email.thread_backfilled` events.

## Prevention

`crates/opensearch_client/src/date_format/test.rs` checks acceptance of zero and
negative dates and verifies that plausibility rejects far-future input.

## Prior art

None found.

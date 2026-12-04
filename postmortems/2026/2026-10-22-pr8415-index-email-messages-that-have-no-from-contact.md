---
pr: 8415
title: "fix(search): index email messages that have no From contact"
date: 2026-10-22
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/src/process/email/upsert.rs"
  - "services/search_processing_service/src/process/email/upsert/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): index email messages that have no From contact

[#8415](https://github.com/macro-inc/macro/pull/8415), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

search-processing-service drops email messages that have no parsed From contact (`email_messages.from_contact_id` is null). `process_upsert_message` requires a sender (`.context("expected from")?`), so the event fails, retries, and is then dropped. The drop is logged as "dropping email event after processing retries were exhausted" (`inbound/kafka_consumer/email.rs:309`).

Prod, 2026-10-13 → 10-20: 694 dropped messages. 652 were `email.message_received` events across 3 mailboxes and 42 were `email.message_draft_synced` events across 7. ([logs](https://us5.datadoghq.com/logs?query=service%3Asearch-processing-service%20status%3Aerror%20%22expected%20from%22&from_ts=1791934200000&to_ts=1792539000000&live=false))

The thread and batch reindex paths in the same file already index these messages with an empty sender (`unwrap_or_default()`). The single-message path had drifted from them, so these messages only become searchable after a full thread reindex.

## Fix

- `process/email/upsert.rs`: a new `upsert_args` function builds the document for all three paths, so they can no longer drift.
  - The single-message path now indexes a message without a From contact with an empty sender instead of failing.
  - It also lowercases `reply_to`, as the reindex paths already did.
  - The thread and batch paths keep their existing behavior.
- `upsert/test.rs`: a message without a From contact produces a document with an empty sender and its content.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

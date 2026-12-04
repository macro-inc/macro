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
source: enriched
---

# fix(search): index email messages that have no From contact

[#8415](https://github.com/macro-inc/macro/pull/8415), merged 2026-10-22.

## Symptom

Email messages without a parsed From contact were dropped from the search index after processing retries.

## Root cause

`process_upsert_message` in `search_processing_service/src/process/email/upsert.rs` required sender metadata and errored when `from_contact_id` was absent.

## Fix

Centralize upsert argument building and allow an empty sender when contact data is unavailable. Keep indexing the message body and remaining fields.

## How it was found

Search processing logs showed sender lookup failures followed by exhausted-retry drops.

## Prevention

`process/email/upsert/test.rs` verifies that a message without a From contact retains its searchable body and gets an empty sender.

## Prior art

- [#5437](https://github.com/macro-inc/macro/pull/5437): Prevented another incomplete metadata case from dropping email during indexing.

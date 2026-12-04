---
pr: 11425
title: "fix(search): leave Outlook trash, junk and deleted mail out of search"
date: 2026-11-23
area: "search"
crates:
  - "email_db_client"
  - "email_e2e"
  - "models_email"
  - "search_processing_service"
paths:
  - ".sqlx/query-8bdb426a2c3c87270135a64a0a627551ba7fc212b887112f939cce7db3ada0ad.json"
  - "crates/email_db_client/src/messages/get_parsed_search.rs"
  - "crates/email_db_client/src/messages/test.rs"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/tests/search.rs"
  - "crates/models_email/src/email/service/message.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/src/process/email/upsert.rs"
  - "services/search_processing_service/src/process/email/upsert/test.rs"
severity: user-facing
source: enriched
---

# fix(search): leave Outlook trash, junk and deleted mail out of search

[#11425](https://github.com/macro-inc/macro/pull/11425), merged 2026-11-23.

## Symptom

Outlook messages in Trash or Junk, or deleted at the provider, could still appear in search.

## Root cause

The search indexer checked Gmail trash and spam labels. Outlook uses mailbox folder state, pending local commands, and a missing-at-provider marker instead.

## Fix

`email_db_client/src/messages/get_parsed_search.rs` reads mailbox facts for all search loaders and sets `excluded_from_search`. Search processing uses the result when updating indexed messages.

## How it was found

_not recorded_

## Prevention

`crates/email_db_client/src/messages/test.rs`, `services/search_processing_service/src/process/email/upsert/test.rs`, and `crates/email_e2e/tests/search.rs` update exclusion coverage.

## Prior art

None found.

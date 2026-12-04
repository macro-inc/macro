---
pr: 5886
title: "fix(email): stop oversized provider values wedging backfill jobs"
date: 2026-08-27
area: "email"
crates:
  - "email_db_client"
  - "email_service"
paths:
  - "crates/email_db_client/src/messages/insert.rs"
  - "crates/email_db_client/src/messages/insert/test.rs"
  - "crates/email_db_client/src/parse/column_limits.rs"
  - "crates/email_db_client/src/parse/column_limits/test.rs"
  - "crates/email_db_client/src/parse/mod.rs"
  - "crates/email_db_client/src/parse/service_to_db.rs"
  - "crates/email_db_client/src/parse/service_to_db/test.rs"
  - "crates/email_db_client/src/threads/insert/test.rs"
  - "services/email_service/src/pubsub/backfill/backfill_message.rs"
  - "services/email_service/src/pubsub/backfill/backfill_thread.rs"
  - "services/email_service/src/pubsub/backfill/db_error.rs"
  - "services/email_service/src/pubsub/backfill/db_error/test.rs"
  - "services/email_service/src/pubsub/backfill/error_handlers.rs"
  - "services/email_service/src/pubsub/backfill/mod.rs"
  - "services/email_service/src/pubsub/backfill/update_metadata.rs"
severity: user-facing
source: enriched
---

# fix(email): stop oversized provider values wedging backfill jobs

[#5886](https://github.com/macro-inc/macro/pull/5886), merged 2026-08-27.

## Symptom

An oversized provider header could leave email backfill indefinitely in progress after the message exhausted retries.

## Root cause

A provider string exceeding a database column width caused SQLSTATE 22001 during insert. The backfill treated every insert failure as retryable, so moving the message to the dead-letter queue left the completion counter short.

## Fix

`crates/email_db_client/src/parse/service_to_db.rs` applies shared column limits to provider fields before insert, covering live sync and backfill. Backfill classifies deterministic data and constraint errors as non-retryable so failed work can be counted.

## How it was found

The PR body records insert errors with SQLSTATE 22001, followed by dead-lettered messages and stalled jobs.

## Prevention

The new tests under `crates/email_db_client/src/parse/`, `src/messages/insert/test.rs`, and `src/threads/insert/test.rs` cover length enforcement and insertion. `services/email_service/src/pubsub/backfill/db_error/test.rs` covers error classification.

## Prior art

None found.

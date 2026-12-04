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
source: backfilled
---

# fix(email): stop oversized provider values wedging backfill jobs

[#5886](https://github.com/macro-inc/macro/pull/5886), merged 2026-08-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A Gmail header longer than the `varchar(n)` it lands in aborted the whole message insert with SQLSTATE 22001, and `backfill_message` mapped every insert failure to `Retryable` — so the message cycled 20 receives into the DLQ, the completion counter never advanced, and the job sat in `InProgress` forever. Provider strings are now clamped to their column widths in the service-to-db mappers every insert path funnels through (oversized recipient addresses dropped, names/mime types/content ids/filenames truncated), which covers live inbox sync as well as backfill. Deterministic DB failures — SQLSTATE class 22 plus not-null and check violations — are also classified `NonRetryable` so the existing handlers count the thread and let the job finish, and `handle_retryable_error` now logs at `warn` since prod ships warn+.

Prod remediation of the ~40 already-wedged jobs and the DLQ drain is a separate operational step.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

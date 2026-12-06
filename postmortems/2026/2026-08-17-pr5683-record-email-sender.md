---
pr: 5683
title: "fix(activity): record email sender"
date: 2026-08-17
area: "activity"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
  - "macro_db_client"
  - "models_email"
paths:
  - ".sqlx/query-3141697998b06e7e2f7ef6c8d38260fd5aedb677cf8c2c41a9cfd1eeb5d0f41e.json"
  - ".sqlx/query-58b8b566779518776b13cabdb3498ac55b426b0493e769ea607618db7e246a71.json"
  - ".sqlx/query-9d88208a8e7ea73f315567eb1f46794e5f09a5a25644028a02e226e3119e229a.json"
  - ".sqlx/query-a939cd7abe81e0f4099bbbdcafd34ec0ddd6f1b08299387468847012ba28cac4.json"
  - ".sqlx/query-bc0bb71825307624ae241d13ee3d1cae2a9e610923e7cd7977b1a7357eebd883.json"
  - ".sqlx/query-d61fd0eda66672d4ba0ed8d648c93fdc9b145bcea0d50bfb62acabba93d5818c.json"
  - ".sqlx/query-da630564e89c0cacb50e8e4b0ce1e41baf5d0476799f63a46b0b0ea3ee342991.json"
  - ".sqlx/query-e049a110febcb8a76c2228e43a3fee8fcfbcb0a787875f10758336f97033c6cd.json"
  - "crates/email/src/domain/models/draft.rs"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/domain/service/send.rs"
  - "crates/email/src/inbound/axum/api_types/draft.rs"
  - "crates/email/src/inbound/axum/api_types/send.rs"
  - "crates/email/src/inbound/axum/send_router.rs"
  - "crates/email/src/inbound/toolset/send_email.rs"
  - "crates/email/src/outbound/email_pg_repo/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/message.rs"
  - "crates/email/src/outbound/email_pg_repo/test/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/test/message.rs"
  - "crates/email_db_client/src/messages/scheduled/get.rs"
  - "crates/email_db_client/src/messages/scheduled/upsert.rs"
  - "crates/macro_db_client/migrations/20260816035007_add_actor_to_email_scheduled_messages.sql"
  - "crates/models_email/src/email/db/message.rs"
  - "crates/models_email/src/email/service/message.rs"
  - "services/email_service/src/api/email/drafts/scheduled/upsert.rs"
  - "services/email_service/src/pubsub/scheduled/process.rs"
severity: user-facing
source: enriched
---

# fix(activity): record email sender

[#5683](https://github.com/macro-inc/macro/pull/5683), merged 2026-08-17.

## Symptom

Sent emails were missing from the activity feed.

## Root cause

The email send data lacked the actor ID used for activity attribution.

## Fix

Pass the authenticated actor into send inputs from the HTTP handler and AI tool. Carry the actor through draft and scheduled email models and persistence, including the scheduled-message migration.

## How it was found

_not recorded_

## Prevention

Update the email repository tests in `crates/email/src/outbound/email_pg_repo/test/draft.rs` and `test/message.rs` for the actor field.

## Prior art

None found.

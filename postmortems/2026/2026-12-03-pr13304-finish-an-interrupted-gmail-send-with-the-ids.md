---
pr: 13304
title: "fix(email): finish an interrupted Gmail send with the ids Gmail returned"
date: 2026-12-03
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_e2e"
  - "email_scheduled_service"
  - "email_service"
  - "gmail_emulator"
  - "macro_db_client"
paths:
  - ".sqlx/query-9edcb307e35ea2be62d3bc1759818c8d79d14d6c36b2b7f165060f8868c86172.json"
  - ".sqlx/query-a863e456a19bb833deeaa88dcd7eec8b4ad6f26b97d50096056d1ed6fd8800f9.json"
  - ".sqlx/query-cbe9ae0d3352631c4014d918c8a0da3de2a436368b81d0b12bcbab85a0f36ef2.json"
  - ".sqlx/query-e4e74ece76de0f62d84e5a0c836583accdede921e63d647ed13c75d0c7be3d25.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/scheduled_delivery.rs"
  - "crates/email/src/domain/scheduled_delivery/state.rs"
  - "crates/email/src/domain/scheduled_delivery/state/test.rs"
  - "crates/email/src/domain/scheduled_delivery/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/scheduled.rs"
  - "crates/email/src/outbound/scheduled_delivery_pg.rs"
  - "crates/email/src/outbound/scheduled_delivery_pg/test/claims.rs"
  - "crates/email/src/outbound/scheduled_delivery_pg/test/support.rs"
  - "crates/email_db_client/src/messages/scheduled/delivery.rs"
  - "crates/email_e2e/tests/send_delivery.rs"
  - "crates/gmail_emulator/AGENTS.md"
  - "crates/gmail_emulator/src/control.rs"
  - "crates/gmail_emulator/src/fault.rs"
  - "crates/gmail_emulator/src/gate.rs"
  - "crates/gmail_emulator/src/lib.rs"
  - "crates/gmail_emulator/src/state.rs"
  - "crates/gmail_emulator/src/test/control.rs"
  - "crates/gmail_emulator/src/test/faults.rs"
  - "crates/macro_db_client/migrations/20261203120002_email_scheduled_delivery_provider_ids.sql"
  - "services/email_scheduled_service/README.md"
  - "services/email_scheduled_service/src/outbound.rs"
  - "services/email_scheduled_service/src/test.rs"
  - "services/email_service/src/outbound/scheduled_delivery.rs"
severity: user-facing
source: enriched
---

# fix(email): finish an interrupted Gmail send with the ids Gmail returned

[#13304](https://github.com/macro-inc/macro/pull/13304), merged 2026-12-03.

## Symptom

A Gmail send could remain delivery-unconfirmed indefinitely after its worker stopped following provider acceptance.

## Root cause

Gmail replaced the submitted Message-ID, so reconciliation by that ID found nothing. The provider's returned IDs existed only in worker memory before completion.

## Fix

Write accepted provider message and thread IDs to the schedule row before final completion. Adopt recorded acceptance on retry and bound provider lookups for submissions whose answer was never recorded.

## How it was found

_not recorded_

## Prevention

`email/src/domain/scheduled_delivery/state/test.rs`, `scheduled_delivery_pg/test/claims.rs`, and `email_e2e/tests/send_delivery.rs` cover durable acceptance and interrupted sends.

## Prior art

None found.

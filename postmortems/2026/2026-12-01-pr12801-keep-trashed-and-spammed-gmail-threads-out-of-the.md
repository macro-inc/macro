---
pr: 12801
title: "fix(email): keep trashed and spammed Gmail threads out of the inbox"
date: 2026-12-01
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_e2e"
  - "email_service"
paths:
  - ".sqlx/query-27b2a7f3c4f6f6c5b02946cd7685385c20cac629c1ba3e39bb952c5d52c7f141.json"
  - ".sqlx/query-28cb329b5b45284d8b0444bdfb24fa3b21b3ea457c0a3e9997aa7e32398ffdde.json"
  - ".sqlx/query-2c60fb423d81ccbc6e60091061c57d5ab0dc8957809fc47554a1ebf416e7a6f0.json"
  - ".sqlx/query-3ddbf7933ae0519cb791993b283d173cd9b3fdf364c9fec47e31371ec1615b5d.json"
  - ".sqlx/query-70cee10f9cf6e3f2b7aa171670924806e84d4c37e89259e2ed0fb60ec379bf9d.json"
  - ".sqlx/query-852f80c00379f21822e42b2fa9ef0e3e9794844f9873a45d827ce102585c2f97.json"
  - "crates/email/src/outbound/email_pg_repo/label.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/threads/update.rs"
  - "crates/email_db_client/src/threads/update/test.rs"
  - "crates/email_e2e/tests/journey_organise.rs"
  - "services/email_service/src/pubsub/label_write_sim/world.rs"
severity: user-facing
source: backfilled
---

# fix(email): keep trashed and spammed Gmail threads out of the inbox

[#12801](https://github.com/macro-inc/macro/pull/12801), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/journey_organise.rs`

## Prior art

_not recorded_

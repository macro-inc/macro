---
pr: 11449
title: "fix(email): remove inboxes whose owner's account is gone"
date: 2026-11-19
area: "email"
crates:
  - "authentication_service"
  - "email_refresh_handler"
paths:
  - ".sqlx/query-ad83af5ac9e9f31185cc1a862ebde13617253ca60a6b443d38ef0269c2e39244.json"
  - "services/authentication_service/src/api/webhooks/user/delete_user_webhook.rs"
  - "services/email_refresh_handler/AGENTS.md"
  - "services/email_refresh_handler/src/domain/ports.rs"
  - "services/email_refresh_handler/src/domain/service.rs"
  - "services/email_refresh_handler/src/domain/service/test.rs"
  - "services/email_refresh_handler/src/outbound/postgres.rs"
  - "services/email_refresh_handler/src/test.rs"
severity: user-facing
source: enriched
---

# fix(email): remove inboxes whose owner's account is gone

[#11449](https://github.com/macro-inc/macro/pull/11449), merged 2026-11-19.

## Symptom

An inbox could remain connected after its owner's account was deleted.

## Root cause

The deletion event could fail to enqueue with no redelivery. Its inbox lookup used the credential holder, who could differ from the owner.

## Fix

Have the hourly `email_refresh_handler` sweep for inboxes with no surviving owner and queue normal removal. Skip those whose removal has started.

## How it was found

Production logs confirmed that failed deletion webhook delivery was not retried.

## Prevention

Added orphan sweep coverage in `email_refresh_handler/src/domain/service/test.rs` and `src/test.rs`.

## Prior art

None found.

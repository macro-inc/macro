---
pr: 11597
title: "fix(email): time out connect and reauth writes on a busy inbox"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
paths:
  - "crates/email/src/domain/mailbox/initialization.rs"
  - "crates/email_db_client/src/links/update.rs"
  - "crates/email_db_client/src/links/update/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api/email/init.rs"
  - "services/email_service/src/api/email/init/test.rs"
  - "services/email_service/src/outbound.rs"
  - "services/email_service/src/outbound/inbox_connection/test.rs"
  - "services/email_service/src/outbound/inbox_connection/transactions.rs"
  - "services/email_service/src/outbound/link_lock.rs"
  - "services/email_service/src/outbound/mailbox_init.rs"
  - "services/email_service/src/outbound/mailbox_init/test.rs"
severity: user-facing
source: enriched
---

# fix(email): time out connect and reauth writes on a busy inbox

[#11597](https://github.com/macro-inc/macro/pull/11597), merged 2026-11-20.

## Symptom

An inbox connect or grant-health write could hold a pooled connection while waiting for CRM contact population to release the inbox row.

## Root cause

The connect and health write transactions did not set a lock timeout, while population held a share lock for its transaction.

## Fix

`services/email_service/src/outbound/link_lock` bounds lock waits on inbox connect, and `crates/email_db_client/src/links/update.rs` does the same for health writes. Initialization maps contention to a retryable response.

## How it was found

_not recorded_

## Prevention

`email_db_client/src/links/update/test.rs` and the email service's inbox connection, mailbox initialization, and init handler tests cover lock contention.

## Prior art

- [#11492](https://github.com/macro-inc/macro/pull/11492): Earlier work bounding mailbox transaction lock waits.
- [#11566](https://github.com/macro-inc/macro/pull/11566): Applied the timeout policy to user writes.

---
pr: 11458
title: "fix(email): back off Outlook subscriptions Graph keeps refusing"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "email_service"
  - "macro_db_client"
  - "outlook_emulator"
paths:
  - ".sqlx/query-23d82983ac7388b0f3b9d28072dae65fdda3ad0f0c4bcd7ee9b69ff86200bf72.json"
  - ".sqlx/query-2da2f01120e8f2da5e9fe8e4214a6eb40211ebfbbf8fac519e26e5842dfe0cbd.json"
  - ".sqlx/query-3a6325fd1d62d1a74eec1b52206439cc0f5f96e1bdf989f583eadb8a083ed67f.json"
  - ".sqlx/query-729497fdca143f04c9656ad4ba4f41f8dd548f2bcd43e737103a3e9c2496c391.json"
  - ".sqlx/query-8637f127a91873e26f59b52f3ff509dd83be7085bd7348b33c39e83c0e0d6dbe.json"
  - ".sqlx/query-c090f0f2fce77531aba3ad995e23971d96f37b8f72a6fc5082bd78e2e2e23095.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox/progress.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/domain/mailbox/watches.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle.rs"
  - "crates/email/src/outbound/mailbox_pg/progress.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/outlook_import.rs"
  - "crates/email/src/outbound/mailbox_pg/test/outlook_subscriptions.rs"
  - "crates/email/src/outbound/mailbox_pg/watches.rs"
  - "crates/email/src/outbound/mailbox_pg/watches/test.rs"
  - "crates/macro_db_client/migrations/20261119072854_outlook_subscription_upkeep_failures.down.sql"
  - "crates/macro_db_client/migrations/20261119072854_outlook_subscription_upkeep_failures.up.sql"
  - "crates/outlook_emulator/src/fault.rs"
  - "crates/outlook_emulator/src/test/faults.rs"
  - "docs/runbooks/outlook-sync.md"
  - "services/email_service/src/outbound/mailbox_init.rs"
  - "services/email_service/src/outbound/mailbox_init/test.rs"
severity: user-facing
source: enriched
---

# fix(email): back off Outlook subscriptions Graph keeps refusing

[#11458](https://github.com/macro-inc/macro/pull/11458), merged 2026-11-19.

## Symptom

Outlook subscription upkeep repeatedly retried provider refusals on a fixed short interval even while polling still synced mail.

## Root cause

`watches.rs` did not persist the failed-run count, so each Graph refusal or transient failure reused the same delay.

## Fix

Track failures in `email_mailbox_watch_work` and use them in `upkeep_retry` for bounded backoff. Reset failures on a new revision and report the count in subscription health and tracing.

## How it was found

The PR body records production mailboxes receiving recurring 403 or 404 responses on the fixed retry cadence.

## Prevention

Update mailbox watch and Outlook subscription tests for backoff and reset behavior.

## Prior art

None found.

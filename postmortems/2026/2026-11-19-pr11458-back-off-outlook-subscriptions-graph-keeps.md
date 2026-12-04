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
source: backfilled
---

# fix(email): back off Outlook subscriptions Graph keeps refusing

[#11458](https://github.com/macro-inc/macro/pull/11458), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Subscription upkeep (the Graph change-notification subscription each Outlook mailbox gets) retried a failed run after a fixed delay, with no count and no backoff: 5 minutes after a 403, 30 seconds after a 404 or a Graph 5xx. Graph repeats some refusals every time, so in production:

- a mailbox whose `POST /subscriptions` Graph refuses with 403 `ExtensionError`, while every mail, calendar and contacts call for it works, has asked Graph every 5 minutes since it connected;
- a mailbox whose every call answers 404 (the subscription create answers 404 `ExtensionError`) asks every 30 seconds;
- renewals and creates that hit Graph 5xx retry every 30 seconds.

Both mailboxes still sync by polling: a subscription only brings notifications, and every folder stream polls about every 2 minutes. Nothing showed that a mailbox was left on polling alone.

Why Graph refuses the first mailbox is not known: our logs keep Graph's error code (`ExtensionError`), never its message, which can quote addresses. Reading the message needs a Graph call on that mailbox.

## Fix

```
upkeep run fails  -> failures += 1, wait 30 s * 2^(failures - 1)
                     capped at 30 min (Graph 5xx, no answer)
                     or 12 h (403, 404, any other 4xx: Graph repeats it)
throttled / token -> own delay, failures unchanged
run works         -> failures = 0, next renewal in 12 h
reconnect, rebind, lifecycle event (revision bump) -> failures = 0, due now
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

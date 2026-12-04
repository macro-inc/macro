---
pr: 8410
title: "fix(email): pace mailbox purges and stop duplicate concurrent deletes"
date: 2026-10-30
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
  - "sqs_worker"
paths:
  - "Cargo.lock"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt/deferred_deletion.rs"
  - "crates/email_db_client/Cargo.toml"
  - "crates/email_db_client/src/links/delete.rs"
  - "crates/email_db_client/src/links/delete/test.rs"
  - "crates/sqs_worker/src/change_message_visibility.rs"
  - "crates/sqs_worker/src/lib.rs"
  - "deny.toml"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/pubsub/link_manager/process.rs"
  - "services/email_service/src/pubsub/link_manager/worker.rs"
  - "services/email_service/src/pubsub/link_manager/worker/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): pace mailbox purges and stop duplicate concurrent deletes

[#8410](https://github.com/macro-inc/macro/pull/8410), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

At about 05:42 UTC every night, `email_refresh_handler` enqueues a delete for each mailbox past the unused (7 days) or inactive (60 days) cutoff. At that point macro-db-prod write IOPS jump from about 400/s to 7,700/s, which trips monitor [16918920](https://us5.datadoghq.com/monitors/16918920). A larger group of mailboxes reaches the 7-day unused cutoff around 10-26.

The worker logs from 10-20 show two causes:

- **Purges run flat out.** 3–6 pubsub tasks each started a purge at 05:42. Each purge ran its 1,000-message transactions back to back, at roughly 300–950 messages a second (118k messages in 124 s, 385k in 1,210 s). Each night purges 2.3–4.9M messages.
- **The same mailbox was purged two or three times at once.** The link-manager worker receives up to 10 messages per poll and handles them one at a time, all under the queue's 300 s visibility timeout. Messages waiting behind a long purge time out and are redelivered to another task. On 10-20, 10 mailboxes were purged by 2–3 workers at the same time, including one with 541k messages, and the copies finished within milliseconds of each other. The per-batch advisory lock from #7914 kept that safe, but each extra worker restarted from the beginning and re-scanned index entries for rows already deleted. It also repeated the CRM teardown and held a worker that could have been doing other work.

## Fix

```
before: receive 10 -> [purge A ............ 20 min ...........][B][C]...
                       B..J time out after 300 s -> redelivered -> purged again elsewhere

after:  receive 1  -> [purge A, renewing visibility every 60 s ][receive next]
        purge loop:   batch(500) -> pause 2 s -> batch(500) -> pause 2 s -> ...
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

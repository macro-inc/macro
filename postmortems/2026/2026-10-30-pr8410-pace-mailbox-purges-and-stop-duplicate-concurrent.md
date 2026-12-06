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
source: enriched
---

# fix(email): pace mailbox purges and stop duplicate concurrent deletes

[#8410](https://github.com/macro-inc/macro/pull/8410), merged 2026-10-30.

## Symptom

Nightly mailbox purges coincided with database write I/O spikes, and the same mailbox could be purged concurrently.

## Root cause

`purge_link` ran full batches back to back. The link manager received multiple messages per poll, and purge work could outlast the visibility timeout.

## Fix

`PurgePacing` adds a pause between full batches. The link manager receives one message per poll and renews visibility while processing it.

## How it was found

Database monitoring showed nightly write I/O spikes. Worker logs showed concurrent purges and repeated work for the same mailbox.

## Prevention

`crates/email_db_client/src/links/delete/test.rs` covers purge pacing, and `services/email_service/src/pubsub/link_manager/worker/test.rs` covers visibility renewal.

## Prior art

- [#7914](https://github.com/macro-inc/macro/pull/7914): converted mailbox purge into the batches paced here.

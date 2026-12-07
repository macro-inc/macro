---
pr: 13748
title: "fix(email): pace refused Gmail label writes and keep a slot for them"
date: 2026-12-04
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "email_service"
  - "sqs_client"
  - "email_e2e"
paths:
  - "crates/email/src/domain/message_labels/gmail_ops.rs"
  - "crates/email/src/domain/message_labels/gmail_ops/error_policy.rs"
  - "crates/email/src/domain/message_labels/gmail_ops/error_policy/test.rs"
  - "crates/email/src/domain/message_labels/gmail_ops/ports.rs"
  - "crates/email/src/domain/message_labels/gmail_ops/test.rs"
  - "crates/email/src/domain/message_labels/gmail_ops/test/events.rs"
  - "crates/email/src/domain/message_labels/gmail_ops/test/fixtures.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/domain/models/error.rs"
  - "crates/email_api_client/src/domain/service.rs"
  - "crates/email_api_client/src/domain/service/send/test.rs"
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/tests/state_labels.rs"
  - "crates/sqs_client/src/gmail.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/outbound/email_api/gmail_gate.rs"
  - "services/email_service/src/outbound/email_api/gmail_gate/test.rs"
  - "services/email_service/src/outbound/message_labels/gmail_ops.rs"
  - "services/email_service/src/pubsub/gmail_ops/process.rs"
  - "services/email_service/src/util/mod.rs"
  - "services/email_service/src/util/sqs_delay.rs"
severity: user-facing
source: written
---

# fix(email): pace refused Gmail label writes and keep a slot for them

[#13748](https://github.com/macro-inc/macro/pull/13748), merged 2026-12-04.

## Symptom

On busy Gmail inboxes, changes made in Macro (archive, read, star, labels) reached Gmail many minutes late, and the label-write queues kept retrying the same writes.

## Root cause

A label write the per-mailbox gate or Gmail refused went to the retry queue at once, then waited the retry queue's fixed 60 s visibility timeout on each further refusal, whatever the refusal's `retry_after` said. Inbox sync used the same live budget as the owner's writes and could hold all of a mailbox's in-flight slots, so the writes kept being refused behind it. Gate refusals were logged at DEBUG as `Local`, without the limit that refused them, so none of this showed per mailbox.

## Fix

Refused writes wait at least the refusal's `retry_after` (up to the cap) and a backoff that doubles from a second, half of it jittered, the whole wait capped at a minute: a delayed send from the primary queue, a visibility change on the retry queue. A new `Sync` gate budget, one slot short of live, runs inbox sync and link maintenance, so the owner's writes find a slot. The gate names the limit that refused a request, and refusals are logged at INFO with `link_id` and origin only.

## How it was found

A read-only look at production logs and queue metrics for delayed label writes: most retries were refused by the local gate rather than by Gmail, and each waited out the fixed visibility timeout.

## Prevention

Unit tests pin the backoff and both queues' delays. Redis gate tests check that `Sync` leaves the last slot to a live write and that refusals name their limit. The email e2e scenario `gmail_a_label_write_turned_away_twice_reaches_gmail_within_seconds` fails when a refused write waits the queue's visibility timeout.

## Prior art

- [#8772](https://github.com/macro-inc/macro/pull/8772): gating every Gmail request per mailbox put background reads and the owner's writes on one budget; backfill got its own share then, and sync gets one now.
- [#13731](https://github.com/macro-inc/macro/pull/13731) `postmortems/2026/2026-12-04-pr13731-sync-gmail-pushes-on-the-stored-label-catalog.md`: the first half of the same delay, inbox sync reading the label catalog on every push.
- [#11158](https://github.com/macro-inc/macro/pull/11158) `postmortems/2026/2026-11-18-pr11158-pace-each-account-s-calls-and-fail-on-unrecovered.md`: retries follow the provider's `Retry-After` rather than a fixed wait.

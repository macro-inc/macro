---
pr: 13731
title: "fix(email): sync Gmail pushes on the stored label catalog"
date: 2026-12-04
area: "email"
crates:
  - "email"
  - "email_service"
  - "email_e2e"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox/inbox_sync.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/gmail_message.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/import_ports.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/stored_catalog.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/history.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/import_fakes.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/imports.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/labels.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/update_labels.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/upsert_message.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/upsert_message/persistence.rs"
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/src/provider_catalog.rs"
  - "crates/email_e2e/tests/search.rs"
  - "crates/email_e2e/tests/state_labels.rs"
  - "crates/email_e2e/tests/sync_ingestion.rs"
  - "services/email_service/src/outbound/inbox_lifecycle/inbox_sync.rs"
  - "services/email_service/src/outbound/inbox_lifecycle/inbox_sync/import_effects.rs"
  - "services/email_service/src/pubsub/inbox_sync/worker.rs"
  - "services/email_service/src/util/redis.rs"
  - "services/email_service/src/util/redis/label_catalog.rs"
severity: user-facing
source: written
---

# fix(email): sync Gmail pushes on the stored label catalog

[#13731](https://github.com/macro-inc/macro/pull/13731), merged YYYY-MM-DD.

## Symptom

On busy Gmail inboxes, changes made in Macro (archive, read, star, labels) reached Gmail many minutes late. Label writes were refused as rate-limited and retried over and over on the queue's visibility timeout.

## Root cause

Inbox sync listed the mailbox's whole label catalog (`labels.list`) on every Gmail push the stored cursor didn't cover, before reading the push's history, and a rate-limited listing requeued the push. Every Gmail call for a mailbox goes through one per-mailbox gate (`gmail_gate.rs`), so these listings filled its window and the owner's own label writes were refused locally. Gmail's throttling fell mostly on the listings, not on the writes.

## Fix

Pushes work from the stored catalog (`inbox_sync/stored_catalog.rs`). Gmail's catalog is read when a message being stored, or a label a message gains, names a user label the stored catalog lacks, and otherwise at most once per mailbox every five minutes, claimed in Redis, for renames and deletions Gmail's history doesn't record. A refresh that can't run never fails or requeues the push. As a side effect, a label made in Gmail between a push's catalog read and the message's fetch is now stored with the message at once, instead of waiting for a later push that changes the message.

## How it was found

A read-only look at production logs and queue metrics for the delayed label writes: the gate's refusals were logged only at DEBUG, the provider's throttles were almost all on `labels.list`, and the inbox sync retry queue received many times more messages than were sent to it.

## Prevention

Unit tests pin the push's order with and without a due refresh, that a refresh which can't run neither fails nor requeues the push, and which labels read Gmail's catalog. The email e2e scenario `gmail_pushes_read_the_labels_only_for_a_label_macro_lacks` counts `labels.list` requests against the Gmail emulator across pushes and fails if plain pushes read the catalog again.

## Prior art

- [#8772](https://github.com/macro-inc/macro/pull/8772): gating every Gmail request per mailbox made background reads and the owner's writes share one budget; this is the first background read moved off the hot path.
- [#11158](https://github.com/macro-inc/macro/pull/11158) `postmortems/2026/2026-11-18-pr11158-pace-each-account-s-calls-and-fail-on-unrecovered.md`: calls sharing an upstream account need pacing by who they serve; the same lesson for a Gmail mailbox.

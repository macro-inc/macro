---
pr: 11698
title: "fix(contacts): leave unparseable worker messages for the DLQ"
date: 2026-11-20
area: "contacts"
crates:
  - "contacts"
paths:
  - "Cargo.lock"
  - "crates/contacts/AGENTS.md"
  - "crates/contacts/Cargo.toml"
  - "crates/contacts/src/inbound/worker.rs"
  - "crates/contacts/src/inbound/worker/test.rs"
severity: user-facing
source: backfilled
---

# fix(contacts): leave unparseable worker messages for the DLQ

[#11698](https://github.com/macro-inc/macro/pull/11698), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The contacts SQS worker deleted any message whose body did not parse as a
`ContactsMessage`, logging only a warning. A malformed message, or one in a
shape the running worker does not understand yet (for example during a
rolling deploy of new contact-list messages), was silently lost.

## Fix

- `crates/contacts/src/inbound/worker.rs`: an unparseable message (no body,
  invalid JSON, unknown shape) now fails processing and is not deleted. The
  `process_message` span records `message_id` and `receive_count`.
- The `contacts` queue (`infra/stacks/contacts-service`, shared `Queue`
  component) already has a redrive policy: visibility timeout 30 s,
  `maxReceiveCount` 5, DLQ `contacts-dlq-<stack>` kept for 14 days, with an
  alarm on any visible DLQ message. A poison message therefore reaches the DLQ
  after about 2.5 minutes instead of looping. No infra change is needed.
- The local queue created by `xtask_local` has no DLQ, so locally such a
  message redelivers every 30 s until retention expires; noted in
  `crates/contacts/AGENTS.md`.
- Tests (`worker/test.rs`, wiremock SQS double): unparseable bodies return an
  error, write nothing and make no SQS call; a processed message is still
  deleted.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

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
source: enriched
---

# fix(contacts): leave unparseable worker messages for the DLQ

[#11698](https://github.com/macro-inc/macro/pull/11698), merged 2026-11-20.

## Symptom

Malformed or newer-format contacts queue messages could disappear after a warning
instead of reaching the dead-letter queue.

## Root cause

The contacts SQS worker deleted messages whose bodies failed to deserialize to
`ContactsMessage`.

## Fix

`crates/contacts/src/inbound/worker.rs` returns an error for an unparseable body and
leaves the message in the queue. The existing redrive policy can then route it to the
dead-letter queue, and the trace records receive context.

## How it was found

_not recorded_

## Prevention

`crates/contacts/src/inbound/worker/test.rs` uses a queue double to check that bad
messages cause no write or deletion and valid processed messages are deleted.

## Prior art

None found.

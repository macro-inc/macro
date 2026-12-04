---
pr: 4950
title: "fix(contacts): preserve explicit email contact relationships"
date: 2026-07-16
area: "contacts"
crates:
  - "contacts"
  - "email_service"
paths:
  - ".sqlx/query-beeb3f92cd18664a6d748be12f52f8051602e6d2aaf7d5194af235e77902265b.json"
  - "CLAUDE.md"
  - "crates/contacts/src/domain/models/messages.rs"
  - "crates/contacts/src/domain/models/messages/test.rs"
  - "crates/contacts/src/domain/ports.rs"
  - "crates/contacts/src/domain/service.rs"
  - "crates/contacts/src/domain/service/test.rs"
  - "crates/contacts/src/inbound/worker.rs"
  - "crates/contacts/src/outbound/ingress.rs"
  - "crates/contacts/src/outbound/repository.rs"
  - "crates/contacts/src/outbound/repository/test.rs"
  - "services/email_service/src/bin/backfill_contacts/process.rs"
  - "services/email_service/src/pubsub/backfill/increment_counters.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
severity: user-facing
source: backfilled
---

# fix(contacts): preserve explicit email contact relationships

[#4950](https://github.com/macro-inc/macro/pull/4950), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- add a distinct explicit-connections contacts queue message while preserving the existing complete-graph message
- publish owner-to-recipient edges from email sync and backfill paths so recipients are not connected to one another
- canonicalize and deduplicate undirected contact edges, ignore self-edges, and reject ambiguous queue payloads

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

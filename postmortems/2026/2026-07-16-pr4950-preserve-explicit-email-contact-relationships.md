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
source: enriched
---

# fix(contacts): preserve explicit email contact relationships

[#4950](https://github.com/macro-inc/macro/pull/4950), merged 2026-07-16.

## Symptom

Email sync and backfill connected recipients to each other in the contacts graph.

## Root cause

The contacts queue message specified a set of users and the consumer created all pairwise relationships.

## Fix

Add an explicit-connections queue message and publish owner-to-recipient edges from email sync and backfill. Canonicalize and deduplicate edges, drop self-edges, and reject ambiguous message shapes.

## How it was found

_not recorded_

## Prevention

Changed tests in `crates/contacts/src/domain/models/messages/test.rs`, `domain/service/test.rs`, and `outbound/repository/test.rs`.

## Prior art

None found.

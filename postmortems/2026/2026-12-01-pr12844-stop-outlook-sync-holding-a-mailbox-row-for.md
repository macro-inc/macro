---
pr: 12844
title: "fix(email): stop Outlook sync holding a mailbox row for minutes"
date: 2026-12-01
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-00b1e2aaf2be5c924aa7fcd54515503be229aad3b1b571f45e0a6a58e6b859ff.json"
  - ".sqlx/query-0b68cf0cefe0db6d9d838da3cc0965a640239828bce6247fb1dd4da376916987.json"
  - ".sqlx/query-0b7d6e01be005b7456de49f2917a5449a93525fc3ebd0adf6bfe5e3be5b2526d.json"
  - ".sqlx/query-5e24ec0ca09e89e6a2bbff1cac5037ed5d5cd1806b5fb161048c3d803d235164.json"
  - ".sqlx/query-67cab79de3e55c1adbd9536da18d79575e5853123abc66053c3e5f952e75e565.json"
  - ".sqlx/query-91d7badfc9cd004327cba280d60690632c8f3c4c802f2b8b385c72413b55e210.json"
  - ".sqlx/query-b7d6442e06e16df8ffb2fffd6f8d736b49e5677930282a1f8113a0b4b59131d0.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/test.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/settle.rs"
  - "crates/email/src/outbound/mailbox_pg/settle/test.rs"
severity: user-facing
source: enriched
---

# fix(email): stop Outlook sync holding a mailbox row for minutes

[#12844](https://github.com/macro-inc/macro/pull/12844), merged 2026-12-01.

## Symptom

New-mail webhooks could time out waiting for an Outlook mailbox row locked by sync.

## Root cause

`maintain_lease` stopped polling ingestion while a renewal waited on a row held by that same ingestion transaction. The transaction could not commit and kept the mailbox link locked.

## Fix

Lease renewal runs alongside the work, and message completion runs after renewal stops. `mailbox_pg/settle.rs` moves the import completion count and follow-up work outside the link-locked transaction.

## How it was found

Webhook lock timeouts exposed mailbox rows held by sync for minutes.

## Prevention

`crates/email/src/domain/mailbox/test.rs` covers lease and work progress. `crates/email/src/outbound/mailbox_pg/settle/test.rs` covers import settlement.

## Prior art

None found.

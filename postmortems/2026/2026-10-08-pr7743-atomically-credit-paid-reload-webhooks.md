---
pr: 7743
title: "fix(billing): atomically credit paid reload webhooks"
date: 2026-10-08
area: "billing"
crates:
  - "ai_billing"
paths:
  - ".sqlx/query-59cfeed91e1becaca22994e1a481dbdf9ff112bc2150f1d33590aa10d3649704.json"
  - ".sqlx/query-6892f4c0b364dc0e872a5b2f7d25f810f250f0c6538ba2ba5039028cff7cb0c9.json"
  - ".sqlx/query-6d7fde916e4f434289c7d0d58238c59fe90acc05d923b75fcf7c7946509ec22b.json"
  - ".sqlx/query-9125e357358995b562dccd6ebf9e5a4bd85f21079aef642ebe3c1beb88e5cb9b.json"
  - ".sqlx/query-e14a1cdd414be53099d0765b82256730865aaa0ba9a1f9e272851a0ca778e6c8.json"
  - "crates/ai_billing/src/domain/ports.rs"
  - "crates/ai_billing/src/domain/service.rs"
  - "crates/ai_billing/src/domain/service/test.rs"
  - "crates/ai_billing/src/outbound/pg_billing_repo.rs"
  - "crates/ai_billing/src/outbound/pg_billing_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(billing): atomically credit paid reload webhooks

[#7743](https://github.com/macro-inc/macro/pull/7743), merged 2026-10-08.

## Symptom

An automatic reload could charge the user without crediting the balance if the ledger write failed.

## Root cause

The webhook committed the reload status as paid before writing credits. A replay skipped the already-paid row.

## Fix

`crates/ai_billing/src/outbound/pg_billing_repo.rs` updates status and books credits in one transaction, retaining payer-first locking and invoice deduplication. The domain service relies on that atomic repository operation.

## How it was found

_not recorded_

## Prevention

`crates/ai_billing/src/outbound/pg_billing_repo/test.rs` forces a failed credit write and checks retry, replay, and credits already booked by the collector.

## Prior art

None found.

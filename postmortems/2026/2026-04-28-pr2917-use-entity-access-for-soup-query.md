---
pr: 2917
title: "fix(call): use entity access for soup query"
date: 2026-04-28
area: "call"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-7ca2625f94aef2b7062954af797b72725b7ae867499427329ef036d7d4df8e38.json"
  - "rust/cloud-storage/.sqlx/query-f32009fa2fba59b598040e667eb240d0f0bef98666123d4f27fb2c3599ae6bd4.json"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo.rs"
severity: user-facing
source: enriched
---

# fix(call): use entity access for soup query

[#2917](https://github.com/macro-inc/macro/pull/2917), merged 2026-04-28.

## Symptom

Soup could omit accessible calls and recordings whose grants came from outside active channel membership.

## Root cause

`pg_call_repo.rs` checked call and recording visibility using active channel participation alone.

## Fix

Build a `user_source_ids` CTE from active channels, teams, and the user's own ID. Use matching `entity_access` grants to filter calls and recordings, then refresh the SQLx query metadata.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2621](https://github.com/macro-inc/macro/pull/2621): addressed which accessible calls appear in soup.

---
pr: 10037
title: "fix(bots): deleting a harness unbinds its agents so their settings stay editable"
date: 2026-11-06
area: "bots"
crates:
  - "bots"
  - "harnesses"
  - "macro_db_client"
paths:
  - "crates/bots/AGENTS.md"
  - "crates/bots/src/domain/service.rs"
  - "crates/bots/src/outbound/pg_bots_repo/tests.rs"
  - "crates/harnesses/AGENTS.md"
  - "crates/macro_db_client/migrations/20261106203941_unbind_agents_from_deleted_harnesses.sql"
severity: user-facing
source: enriched
---

# fix(bots): deleting a harness unbinds its agents so their settings stay editable

[#10037](https://github.com/macro-inc/macro/pull/10037), merged 2026-11-06.

## Symptom

An agent bound to a deleted harness could not be edited and returned “unknown harness.”

## Root cause

The harness was soft-deleted, so the foreign key's delete action never cleared `agent_configs.harness_id`. Patches revalidated the stale binding even when changing other fields.

## Fix

Add a migration that unbinds agents when a harness is soft-deleted and clears old stale bindings. In `crates/bots/src/domain/service.rs`, require the runtime binding only when the request selects the runtime.

## How it was found

_not recorded_

## Prevention

Update `crates/bots/src/outbound/pg_bots_repo/tests.rs` for deleted harness bindings and patch behavior.

## Prior art

None found.

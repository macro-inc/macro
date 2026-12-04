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
source: backfilled
---

# fix(bots): deleting a harness unbinds its agents so their settings stay editable

[#10037](https://github.com/macro-inc/macro/pull/10037), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

Patching any setting of an agent that ran on a since-deleted macrod harness failed with `400: unknown harness`, from the SDK, code mode, and the `ConfigureAgent` tool alike. Harnesses are soft-deleted (`deleted_at`), so the `agent_configs.harness_id` foreign key's `ON DELETE SET NULL` never fired: agents kept pointing at a dead harness row, and every patch re-validated that binding, even one that only changed instructions.

## Fix

- Migration: soft-deleting a harness now unbinds its agents through a trigger (the same outcome as a hard delete), and existing bindings to deleted harnesses are cleared. The `macrod` agents become unbound until someone rebinds them; the web app already shows those as offline.
- `bots`: the `macrod` ⇔ `harness_id` pairing is checked only for a runtime the request chooses (create, PUT, or a patch that names `harness`). A patch that leaves the runtime out keeps the current binding, so an unbound agent stays editable. Choosing `macrod` still needs a live, usable harness.
- Tests: patching keeps the runtime for in-memory, Cursor, and macrod agents; deleting a harness leaves its agent unbound and patchable, refuses rebinding to the deleted harness or to none, and accepts a live one.
- `AGENTS.md` gotchas for `bots` and `harnesses`.

Decision: unbinding lives in the database (trigger) rather than in `harnesses`' delete query, because `agent_configs` belongs to `bots` and the hard-delete path already behaves this way through the foreign key.

MACRO-4970

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/bots/src/outbound/pg_bots_repo/tests.rs`

## Prior art

_not recorded_

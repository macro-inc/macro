---
pr: 11812
title: "fix(import): keep reviewed plans in a stable order"
date: 2026-11-24
area: "import"
crates:
  - "import"
paths:
  - ".sqlx/query-1777373a80fd7b413e868016b30f13ac4f6f3d819c7d957e90abc8bd037c7f8f.json"
  - ".sqlx/query-5593bb126af16dcfe4b499cf3383739c766e26392e02575ae98d7ce5f09cc50e.json"
  - "crates/import/AGENTS.md"
  - "crates/import/src/outbound/pg_import_repo.rs"
  - "crates/import/src/outbound/pg_import_repo/plan.rs"
  - "crates/import/src/outbound/pg_import_repo/plan/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/development/database.md"
severity: user-facing
source: enriched
---

# fix(import): keep reviewed plans in a stable order

[#11812](https://github.com/macro-inc/macro/pull/11812), merged 2026-11-24.

## Symptom

Import plan rows staged together could change relative order between review, writing, and completion.

## Root cause

The ledger ordered rows only by their creation timestamp, which was shared by siblings staged in one transaction.

## Fix

`pg_import_repo/plan.rs` assigns UUIDv7 IDs and uses ID as a timestamp tie-breaker in SQL and the merged list. `pg_import_repo.rs` also bounds the ledger list with a local statement timeout.

## How it was found

_not recorded_

## Prevention

`pg_import_repo/plan/test.rs` checks stable order for 128 sibling rows across the plan lifecycle.

## Prior art

None found.

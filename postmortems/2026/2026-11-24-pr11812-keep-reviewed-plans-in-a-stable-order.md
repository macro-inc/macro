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
source: backfilled
---

# fix(import): keep reviewed plans in a stable order

[#11812](https://github.com/macro-inc/macro/pull/11812), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Rows staged together share one creation timestamp. Sorting only by that timestamp lets siblings move between review, writing and completion when their ledger rows are updated.

## Fix

- Mint UUIDv7 IDs for newly staged plan rows and use ID ascending to break timestamp ties in SQL and the final owner/team merge. Existing IDs remain unchanged; tied legacy rows gain a stable but arbitrary order rather than reconstructing their original order.
- Bound the existing owner/team ledger list with a local 15-second statement timeout. No migration, index, API or query-scope change.
- Cover 128 non-alphabetical siblings staged in one transaction across review, writing and completion, including IDs spanning a millisecond boundary. Update the import guide and database preparation safety steps.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

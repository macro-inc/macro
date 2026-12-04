---
pr: 7412
title: "fix(databases): mark current column types and hide impossible conversions"
date: 2026-10-02
area: "databases"
crates:
  - "databases"
  - "web"
paths:
  - "apps/web/src/features/block-database/components/column-type-menu.test.tsx"
  - "apps/web/src/features/block-database/components/column-type-menu.tsx"
  - "crates/databases/src/domain/service/casts.rs"
  - "crates/databases/src/domain/service/test/casts.rs"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: enriched
---

# fix(databases): mark current column types and hide impossible conversions

[#7412](https://github.com/macro-inc/macro/pull/7412), merged 2026-10-02.

## Symptom

The database column type menu could miss the current-type checkmark and offer conversions that could not convert any populated cell.

## Root cause

The menu compared raw types and the cast policy did not filter out wholly unconvertible targets.

## Fix

Normalize numeric and tag selects and compare relation targets in `column-type-menu.tsx`. Make selecting the current type a no-op and omit impossible conversions through the database cast policy.

## How it was found

_not recorded_

## Prevention

Add menu and domain tests in `apps/web/src/features/block-database/components/column-type-menu.test.tsx` and `crates/databases/src/domain/service/test/casts.rs`.

## Prior art

None found.

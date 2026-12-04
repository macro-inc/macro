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
source: backfilled
---

# fix(databases): mark current column types and hide impossible conversions

[#7412](https://github.com/macro-inc/macro/pull/7412), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Change type now checks the current column kind, including numeric selects, tags, multi-valued entity references, and relations. Choosing the checked item makes no write. Conversions that cannot convert any nonempty cell are omitted; empty columns remain convertible and partially convertible columns keep their existing preview flow.

Validation: 14 Rust cast tests, 11 frontend menu tests, full frontend TypeScript, `just check`, and five review lenses passed. Chromium confirmed the numeric multi-select checkmark, absent Date option, and no mutation when choosing the current item. Conversion policy remains in the databases domain service; authorization boundaries are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/components/column-type-menu.test.tsx`

## Prior art

_not recorded_

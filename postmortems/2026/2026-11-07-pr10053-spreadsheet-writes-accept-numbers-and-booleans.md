---
pr: 10053
title: "fix(sdk): spreadsheet writes accept numbers and booleans, and new sheets keep their id"
date: 2026-11-07
area: "sdk"
crates:
  - "ai-editing-worker"
  - "documents"
  - "sdk"
  - "spreadsheet"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/spreadsheetCellInput.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/spreadsheetCellValue.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/documents/src/domain/spreadsheet/models.rs"
  - "crates/documents/src/domain/spreadsheet/test.rs"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/documents/namespace.ts"
  - "packages/sdk/src/entities/documents/spreadsheet.ts"
  - "packages/sdk/tests/spreadsheet.test.ts"
  - "packages/spreadsheet/src/ai-types.ts"
  - "packages/spreadsheet/src/ai-workbook.test.ts"
  - "packages/spreadsheet/src/ai-workbook.ts"
  - "services/ai-editing-worker/src/spreadsheet/runtime.test.ts"
  - "services/ai-editing-worker/src/spreadsheet/schema.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): spreadsheet writes accept numbers and booleans, and new sheets keep their id

[#10053](https://github.com/macro-inc/macro/pull/10053), merged 2026-11-07.

## Symptom

_not recorded_

## Root cause

Browser QA of code mode on dev found two linked failures. An agent creating a spreadsheet wrote number cell values with `applyEdits` and got a 400: the edit and calculate routes typed a cell's `value` as a string. The error ended the program before it returned, so the agent lost the spreadsheet it had just created and spent over a hundred calls scanning recent documents for it.

MACRO-4964

## Fix

A cell value is now a typed union end to end, carried unchanged to the engine, which is the one place that turns it into cell source:

```
SDK / API / tool  ──value: "Item" | 42 | true | "=SUM(B2:B9)" | null──▶  DSS (Rust, untagged enum)
        ──same JSON──▶  ai-editing-worker (zod union)  ──▶  engine cellSource():
                                 "Item" → "Item"   42 → "42"   true → "TRUE"   null → "" (empties, keeps formatting)
```

Strings are still sent as strings, so the worker and the storage service can deploy in either order: old workers only miss the new non-string values, which fail today anyway.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/tests/spreadsheet.test.ts`
- `packages/spreadsheet/src/ai-workbook.test.ts`
- `services/ai-editing-worker/src/spreadsheet/runtime.test.ts`

## Prior art

_not recorded_

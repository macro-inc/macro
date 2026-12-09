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
source: enriched
---

# fix(sdk): spreadsheet writes accept numbers and booleans, and new sheets keep their id

[#10053](https://github.com/macro-inc/macro/pull/10053), merged 2026-11-07.

## Symptom

An agent received HTTP 400 when it supplied numeric spreadsheet cell values.

## Root cause

`SpreadsheetCellInput.value` was typed as a string at the edit and calculate boundary.

## Fix

Introduce `SpreadsheetCellValue` as a union for text, numbers, booleans, and null. Carry the typed value through the SDK and API and convert it to cell source in the engine.

## How it was found

Browser QA reproduced the failure during a code-mode spreadsheet edit.

## Prevention

Added typed write cases in `documents/src/domain/spreadsheet/test.rs`, `packages/sdk/tests/spreadsheet.test.ts`, and `packages/spreadsheet/src/ai-workbook.test.ts`.

## Prior art

None found.

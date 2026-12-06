---
pr: 7684
title: "fix(sheets): allow inserting and deleting rows and columns in connected workbooks"
date: 2026-10-07
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/collaboration.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetHeaderMenu.tsx"
  - "apps/web/src/features/block-spreadsheet/primitives/create-spreadsheet-store.test.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-spreadsheet-store.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(sheets): allow inserting and deleting rows and columns in connected workbooks

[#7684](https://github.com/macro-inc/macro/pull/7684), merged 2026-10-07.

## Symptom

Saved spreadsheets disabled row and column insert and delete. An inserted column could also exceed persisted sheet width.

## Root cause

The store permitted structural edits only for local workbooks and persisted row growth without column growth.

## Fix

Allow local or connected sources in `create-spreadsheet-store.ts`, keeping the revision check during moves. Record `spreadsheetColumnAdditions` alongside row additions.

## How it was found

A user reported that insert actions were disabled in a saved workbook.

## Prevention

Test connected editing, persistence, and undo in `create-spreadsheet-store.test.ts` and synchronized editing in `collaboration.browser.e2e.ts`.

## Prior art

None found.

---
pr: 13218
title: "fix(lexical-core): import tables nested in list items"
date: 2026-12-03
area: "lexical-core"
crates:
  - "lexical-core"
paths:
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/tests/list-nested-tables.test.ts"
  - "packages/lexical-core/transformers/tables.ts"
severity: user-facing
source: enriched
---

# fix(lexical-core): import tables nested in list items

[#13218](https://github.com/macro-inc/macro/pull/13218), merged 2026-12-03.

## Symptom

Pipe tables nested beneath Markdown list items appeared as literal pipe text in created or replaced document content.

## Root cause

The table transformer only matched rows starting at the first column, so indented rows never reached the table importer.

## Fix

Accept indentation in `E_TABLE_NODE` and `isolatePipeTables` in `packages/lexical-core/transformers/tables.ts`. Import the table after the containing item and retain ordered-list numbering for items that follow.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/list-nested-tables.test.ts` covers both import paths and list continuation.

## Prior art

None found.

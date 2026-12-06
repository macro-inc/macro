---
pr: 11541
title: "fix(ai-editing-worker): parse pipe tables in markdown body writes"
date: 2026-11-20
area: "ai-editing-worker"
crates:
  - "ai-editing-worker"
  - "lexical-core"
paths:
  - "packages/lexical-core/tests/tables.test.ts"
  - "packages/lexical-core/transformers/tables.ts"
  - "packages/lexical-core/transformers/transformers.ts"
  - "services/ai-editing-worker/AGENTS.md"
  - "services/ai-editing-worker/src/ai-editing/ai-toolkit/session.ts"
  - "services/ai-editing-worker/src/markdown/body.test.ts"
  - "services/ai-editing-worker/src/markdown/body.ts"
severity: user-facing
source: enriched
---

# fix(ai-editing-worker): parse pipe tables in markdown body writes

[#11541](https://github.com/macro-inc/macro/pull/11541), merged 2026-11-20.

## Symptom

Writing a Markdown body through the SDK saved pipe tables as literal paragraphs, even though creating a document from the same Markdown made a table.

## Root cause

The body write in `services/ai-editing-worker/src/markdown/body.ts` used only the internal transformers.

## Fix

Add `E_TABLE_NODE` for body writes and qualify pipe table runs with `isolatePipeTables` in `packages/lexical-core/transformers/tables.ts`. Only valid header and delimiter shapes enter the table importer.

## How it was found

_not recorded_

## Prevention

Cover parsing in `packages/lexical-core/tests/tables.test.ts` and `services/ai-editing-worker/src/markdown/body.test.ts`.

## Prior art

None found.

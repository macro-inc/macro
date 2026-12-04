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
source: backfilled
---

# fix(ai-editing-worker): parse pipe tables in markdown body writes

[#11541](https://github.com/macro-inc/macro/pull/11541), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A markdown body written through `POST /markdown` (the SDK's `Document.setContent`, used from code mode) was parsed with `INTERNAL_TRANSFORMERS` only. That set reads `<m-table>` but not GitHub pipe tables, so a pipe table was saved as a paragraph of literal `|` text, while the chips in its cells still parsed. Documents created from the same markdown (`documents.create` → lexical-service `markdown-snapshot`, `ALL_TRANSFORMERS`) already got a real table.

## Fix

- Body writes parse the internal set plus `E_TABLE_NODE` (`services/ai-editing-worker/src/markdown/body.ts`). No other external importer is added: the rest of the external set (HTML entities, external mention forms) would re-import unchanged internal blocks differently and replace them, losing their ids and comment marks.
- `isolatePipeTables` (`packages/lexical-core/transformers/tables.ts`) runs first and limits that to real GitHub tables. `E_TABLE_NODE` alone reads any line between pipes as a row and appends rows to a table on the line above. So a run of pipe lines counts as a table only when it has a header row and a delimiter row with as many columns, and it gets a blank line above it; short body rows are padded with empty cells. Other pipe lines outside fenced code, and a run whose lines are already text in a current paragraph, get their leading pipe escaped and stay text. A pipe-delimited paragraph, which the internal format writes unescaped, therefore writes back unchanged with its id and comments, and a table written on the line after an existing table stays a separate table.
- `protectEmptyParagraphLines` and `isolatePipeTables` share the fence scan through `codeFenceLines`.
- `loadMarkdown` takes the transformer set, defaulting to the internal one as before.
- Tests: header and body rows, alignment, escaped pipes, backslashes, task and user chips in cells, empty trailing cells; ids, a comment mark and an existing `<m-table>` kept when a pipe table is added; a read-back body writes back as a no-op; a commented `| plain text |` paragraph, and a commented paragraph holding header + delimiter + body lines, stay text with their comments and ids on unchanged and unrelated writes; a table on the line after an existing table stays a separate table; pipe lines in fenced code are left alone.
- `services/ai-editing-worker/AGENTS.md` notes the parse set.

Existing documents whose pipe tables were saved as literal text are not migrated, and keep that text on writes that send it unchanged.

Macro task: https://macro.com/app/task/01a1f652-691b-7a17-8d30-b674274641e0

Macro: MACRO-6214

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/lexical-core/tests/tables.test.ts`
- `services/ai-editing-worker/src/markdown/body.test.ts`

## Prior art

_not recorded_

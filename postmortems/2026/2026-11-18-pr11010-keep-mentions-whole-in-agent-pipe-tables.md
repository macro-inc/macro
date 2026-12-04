---
pr: 11010
title: "fix(lexical-core): keep mentions whole in agent pipe tables"
date: 2026-11-18
area: "lexical-core"
crates:
  - "lexical-core"
paths:
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/tests/channel-mentions.test.ts"
  - "packages/lexical-core/tests/sdk-entry.test.ts"
  - "packages/lexical-core/tests/tables.test.ts"
  - "packages/lexical-core/transformers/tables.ts"
severity: user-facing
source: backfilled
---

# fix(lexical-core): keep mentions whole in agent pipe tables

[#11010](https://github.com/macro-inc/macro/pull/11010), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

When an agent puts a person mention in a Markdown pipe table, both in a chat answer and in a document it creates, the table breaks apart. The row splitter cut cells at every `|`, including the one inside the mention's `macro|…` user id. Cells also could not import mention or math tags, so the cell showed raw JSON. The mention was neither a chip nor recorded for the document.

## Fix

- **Cells.** As in GFM, a pipe separates cells unless it is escaped (`\|`, code spans included). It also stays inside a complete `<m-…>{json}</m-…>` tag, so an unclosed tag cannot swallow the next cells. Cells import every inline chip a paragraph imports, unknown tags included, and `<m-katex-equation>`. They export them as a paragraph does. Literal pipes in cell text are escaped on export, so tables round-trip.
- **Valid GFM.** Every exported pipe table has a delimiter row after its first row, carrying the column alignment. Before this change, `document.content()` returned tables with no delimiter.
- **Headers and alignment.** A delimiter right after the first row makes that row a header row and sets each column's alignment (`:---`, `:---:`, `---:`) on its cells. The internal `<m-table>` XML keeps alignment in an `align` cell attribute. Alignment never overwrites a cell's own. A delimiter-looking line anywhere else is an ordinary row. Tables without a delimiter load as body rows, as before.
- **Agent reads.** The lossless sets that agents read keep the full `<m-user-mention>{userId,…}` in cells, and a new test round-trips it through the internal set.
- **Known separate issue, not changed here:** `document.content()` / `contentWithRevision()` and task context read the external target. That target writes every mention as `@name`, in paragraphs too, so an agent's read-modify-write through `setContent` collapses mentions. This PR makes table cells match paragraphs there.

Everything is in `packages/lexical-core`. The web renderers and lexical-service, which records mentions, use it directly.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/lexical-core/tests/channel-mentions.test.ts`
- `packages/lexical-core/tests/sdk-entry.test.ts`
- `packages/lexical-core/tests/tables.test.ts`

## Prior art

_not recorded_

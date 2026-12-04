---
pr: 8076
title: "fix(editor): keep date mentions in table cells"
date: 2026-10-15
area: "editor"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableCellContent.test.ts"
  - "packages/lexical-core/tests/tables.test.ts"
  - "packages/lexical-core/transformers/tables.ts"
severity: user-facing
source: backfilled
---

# fix(editor): keep date mentions in table cells

[#8076](https://github.com/macro-inc/macro/pull/8076), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- [x] `packages/lexical-core/tests/tables.test.ts` — date mention import/export in `m-table` and pipe-table cells
- [x] `tableCellContent.test.ts` — cell transform keeps an appended date mention (wrapped in a paragraph)
- [x] `just check`

Review `tables.ts` with ignore-whitespace; Biome reformatted the file when it was touched.


<div><a href="https://cursor.com/agents/bc-5c1c4336-421c-4497-84a6-ca9db01e752a?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-5c1c4336-421c-4497-84a6-ca9db01e752a&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

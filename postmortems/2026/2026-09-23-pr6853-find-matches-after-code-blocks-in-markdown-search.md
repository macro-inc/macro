---
pr: 6853
title: "fix(web): find matches after code blocks in markdown search"
date: 2026-09-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.ts"
severity: user-facing
source: backfilled
---

# fix(web): find matches after code blocks in markdown search

[#6853](https://github.com/macro-inc/macro/pull/6853), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Markdown Cmd-F lost every match after a code block (or any node whose text contains a newline): the search tracked node positions against the document text with hand-maintained offsets that drifted there, so words like "fan-out" below the first code block reported no matches. The search now flattens the tree once into text plus a per-node segment map and maps each match onto the nodes it covers, which also replaces about 400 lines of offset bookkeeping; the offset list shape the find bar and replace commands consume is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.test.ts`

## Prior art

_not recorded_

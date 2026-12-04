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
source: enriched
---

# fix(web): find matches after code blocks in markdown search

[#6853](https://github.com/macro-inc/macro/pull/6853), merged 2026-09-23.

## Symptom

Markdown Find missed every occurrence after a code block or another node containing a newline.

## Root cause

The find-and-replace plugin's manual node offsets drifted from the flattened text at multiline nodes.

## Fix

Flatten the editor tree once into searchable text and a map of node segments. Use that map to translate matches back into the existing offset format consumed by find and replace.

## How it was found

_not recorded_

## Prevention

Add multiline and cross-node coverage in `LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.test.ts`.

## Prior art

- [#6298](https://github.com/macro-inc/macro/pull/6298): Earlier fix to include task chip node text in Markdown Find.

---
pr: 1408
title: "fix(md): fix space on empty line \u2013 add conversionOnly flag to appropriate markdown transformers"
date: 2026-02-09
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/markdown-shortcuts/markdownShortcutsPlugin.ts"
  - "js/app/packages/lexical-core/transformers/index.ts"
  - "js/app/packages/lexical-core/transformers/transformers.ts"
severity: user-facing
source: enriched
---

# fix(md): fix space on empty line – add conversionOnly flag to appropriate markdown transformers

[#1408](https://github.com/macro-inc/macro/pull/1408), merged 2026-02-09.

## Symptom

Pressing Space on an empty Markdown line could be intercepted by the shortcut plugin.

## Root cause

`markdownShortcutsPlugin.ts` registered transformers that were intended only for markdown conversion as typing shortcuts.

## Fix

`lexical-core/transformers/transformers.ts` marks conversion-only transformers, including `BR_TAG_TO_SPACE`. The shortcut plugin filters those transformers out when it registers typing shortcuts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

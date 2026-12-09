---
pr: 2556
title: "fix(md): make task creation not fail when listitem text length exceeds backend limit"
date: 2026-04-14
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/checkbox-to-task/checkboxParsing.ts"
  - "js/app/packages/core/util/taskCreation.ts"
severity: user-facing
source: enriched
---

# fix(md): make task creation not fail when listitem text length exceeds backend limit

[#2556](https://github.com/macro-inc/macro/pull/2556), merged 2026-04-14.

## Symptom

Converting a checkbox item into a task could fail for some list item content.

## Root cause

In `checkboxParsing.ts`, `$parseCheckboxNode` extracted the title from exported Markdown.

## Fix

Derive the title from Lexical children in `js/app/packages/core/component/LexicalMarkdown/plugins/checkbox-to-task/checkboxParsing.ts`. Normalize whitespace and skip user and date mention nodes, which become task properties.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

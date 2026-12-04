---
pr: 4314
title: "fix(md): remove tabindex on checklist li's - firefox fix"
date: 2026-06-24
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/Notebook.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/checklist/checklistPlugin.ts"
  - "js/lexical-core/nodes/AwaitNode.ts"
  - "js/lexical-core/nodes/CompletionNode.ts"
  - "js/lexical-core/nodes/UnlinkedTextNode.ts"
severity: user-facing
source: enriched
---

# fix(md): remove tabindex on checklist li's - firefox fix

[#4314](https://github.com/macro-inc/macro/pull/4314), merged 2026-06-24.

## Symptom

Firefox had a focus issue on Markdown checklist items.

## Root cause

Lexical added `tabindex` to checklist list items.

## Fix

`checklistPlugin.ts` registers a handler to remove the attribute from checklist item elements. The patch also persists the notebook debugger toggle and defines `importDOM` on several custom Lexical nodes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 742
title: "fix(md): make markdown areas safer under suspense"
date: 2025-12-22
area: "md"
crates: []
paths:
  - "js/app/packages/block-channel/component/MarkdownArea.tsx"
  - "js/app/packages/block-md/component/InstructionsEditor.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatMarkdownArea.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/debug/EditorTestPage.tsx"
severity: user-facing
source: backfilled
---

# fix(md): make markdown areas safer under suspense

[#742](https://github.com/macro-inc/macro/pull/742), merged 2025-12-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Under certain suspense situations, the lexical editor gets bound to a rootElement that does not have access to the correct window. this waits to bind root until its actually connected (via resize listener)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

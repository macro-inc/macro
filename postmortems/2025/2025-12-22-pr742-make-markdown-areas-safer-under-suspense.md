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
source: enriched
---

# fix(md): make markdown areas safer under suspense

[#742](https://github.com/macro-inc/macro/pull/742), merged 2025-12-22.

## Symptom

Under Suspense, a Markdown editor could initialize with a root that lacked the correct window context.

## Root cause

The editor mount lifecycle could call `setRootElement` before the content-editable node connected to the document.

## Fix

The Markdown editors and composers wait for `onElementConnect` before passing the root to Lexical. The channel editor moves initial focus and mount-ref setup into that callback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

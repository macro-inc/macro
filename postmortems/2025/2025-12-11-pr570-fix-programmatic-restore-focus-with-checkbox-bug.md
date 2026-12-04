---
pr: 570
title: "fix(md): fix programmatic restore focus with checkbox bug"
date: 2025-12-11
area: "md"
crates: []
paths:
  - "js/app/packages/block-channel/component/MarkdownArea.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatMarkdownArea.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/restore-focus/index.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/restore-focus/restoreFocusPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): fix programmatic restore focus with checkbox bug

[#570](https://github.com/macro-inc/macro/pull/570), merged 2025-12-11.

## Symptom

_not recorded_

## Root cause

The channel markdown area and chat composer called `editor.focus()` on every `focusin`, including focus acquired by a pointer action.

## Fix

 `restoreFocusPlugin.ts` records pointer input and lets pointer-driven focus proceed through the browser. The channel, document, and composer editors use the shared plugin to restore the Lexical selection on programmatic focus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#26](https://github.com/macro-inc/macro/pull/26): addressed earlier focus issues in the composers and chat editor.

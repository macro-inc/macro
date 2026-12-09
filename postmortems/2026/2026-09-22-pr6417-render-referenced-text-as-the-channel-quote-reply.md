---
pr: 6417
title: "fix(agent): render referenced text as the channel quote reply"
date: 2026-09-22
area: "agent"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/ui/Thought.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PasteNode.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/QuoteReplyPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ReplyTarget.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/paste/PasteActionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/paste/PasteTextViewer.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/paste/ReferencedText.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/paste/usePasteNode.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agent): render referenced text as the channel quote reply

[#6417](https://github.com/macro-inc/macro/pull/6417), merged 2026-09-22.

## Symptom

Using Reply to this on selected agent transcript text produced a code-style block. Expanded thought text could not be selected for quoting.

## Root cause

The Lexical paste decorator used a shared rendering path for pasted content and reply references, and `Thought.tsx` did not enable native selection.

## Fix

Extract `QuoteReplyPreview.tsx` and use it for the reply reference to show a single-line preview with a full-text viewer. Keep code-fence rendering for pasted text and enable selection in `Thought.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

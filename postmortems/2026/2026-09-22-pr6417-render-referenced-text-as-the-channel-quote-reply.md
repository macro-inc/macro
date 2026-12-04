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
source: backfilled
---

# fix(agent): render referenced text as the channel quote reply

[#6417](https://github.com/macro-inc/macro/pull/6417), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Selecting agent transcript text and choosing **Reply to this** now inserts a single-line quote preview matching channel replies. Clicking it opens the full referenced text; the editable menu supports Copy, Convert to text, and Delete. Pasted text retains its existing code-fence appearance.

Expanded **Thought** text now allows native selection, so it can be highlighted and quoted too. The branch is rebased onto main and preserves the disabled state of reply targets while document metadata loads. No Lexical serialization changes.

Validation:
- `just check` and web TypeScript checking pass.
- Core/Lexical: 154 files, 1,448 tests passing; agent feature: 32 files, 248 tests passing.
- Chromium: drag-select transcript prose, insert the reference into the gallery composer, open its viewer, and convert it to text. Expanded Thought text reproduced the missing-selection issue before the fix and supports drag-selection, Reply to this, and the reference viewer afterward.
- Updated the AI chat app agent guide.

All GitHub CI workflows pass on `5fcbed6a0`, including the full web test suite, typecheck, lint, build, and preview deployment.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

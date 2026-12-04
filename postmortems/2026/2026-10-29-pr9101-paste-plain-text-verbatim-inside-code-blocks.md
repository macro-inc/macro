---
pr: 9101
title: "fix(editor): paste plain text verbatim inside code blocks"
date: 2026-10-29
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/code-paste.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(editor): paste plain text verbatim inside code blocks

[#9101](https://github.com/macro-inc/macro/pull/9101), merged 2026-10-29.

## Symptom

Pasting an internal link into a code block could insert nothing. Markdown pasted there could lose literal punctuation.

## Root cause

`textPastePlugin.ts` converted the link to a mention or parsed text as Markdown before checking the code-block context.

## Fix

The paste handler detects a code ancestor and inserts the clipboard's plain text directly before conversion. File pastes still use the attachment flow.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Input/browser-test/code-paste.browser.e2e.ts` checks that links and Markdown remain literal in code blocks.

## Prior art

None found.

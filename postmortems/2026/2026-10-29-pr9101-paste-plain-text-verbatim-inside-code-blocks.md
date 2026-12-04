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
source: backfilled
---

# fix(editor): paste plain text verbatim inside code blocks

[#9101](https://github.com/macro-inc/macro/pull/9101), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Pasting a Macro link into a code block inserted nothing, because the link became a mention that the code highlighter then dropped, and other pasted text was parsed as Markdown and lost its `#`, `-` and `**`. Inside a code block the paste handler now inserts the clipboard's plain text as is, before any mention, pasted-chip or Markdown conversion; file pastes still attach. The channel composer browser suite gains a regression for both cases.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/code-paste.browser.e2e.ts`

## Prior art

_not recorded_

---
pr: 7049
title: "fix(editor): keep Ctrl+Left on the current word after a leading mention"
date: 2026-09-26
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/pluginManager.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/word-navigation/wordNavigationPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/word-navigation/wordNavigationPlugin.ts"
severity: user-facing
source: backfilled
---

# fix(editor): keep Ctrl+Left on the current word after a leading mention

[#7049](https://github.com/macro-inc/macro/pull/7049), merged 2026-09-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On Linux and Windows, Ctrl+Left moves by word. Lexical dispatches that key as move-to-start, and `@lexical/rich-text` then pinned the caret to the start of the block whenever the paragraph opened with an inline decorator (an @mention). Ctrl+Left from anywhere in the message jumped to the start.

The rich-text handler stays in place for Cmd+Left on Apple, where that shortcut really does mean "line start" and the browser cannot place the caret before a `contenteditable=false` chip on its own. On other platforms the command is swallowed so the browser keeps moving by word. Firefox still will not step backward out of the text node that follows the chip, so from that offset the caret moves to just before the mention.

## How it was found

_not recorded_

## Prevention

Reproduced in Firefox 153 and Chrome on Linux with a Lexical rich-text editor whose first child is an inline `contenteditable=false` mention:

- Before: Ctrl+Left from the middle of the following text moved the selection to element offset 0.
- After: Ctrl+Left walks one word at a time. Shift+Ctrl+Left selects only that word. From the text node immediately after the mention, Ctrl+Left steps in front of the chip. A paragraph with no leading mention is unchanged.
- Native contenteditable (no Lexical) already moved by word, including with a mention at the start, so this was the rich-text command handler.

`vitest` for `wordNavigationPlugin.test.ts` (5 tests). Biome, oxlint, and ast-grep on the changed files.


<div><a href="https://cursor.com/agents/bc-78fe7d51-c295-4f38-8f4b-b376d34f4ec2?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-78fe7d51-c295-4f38-8f4b-b376d34f4ec2&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

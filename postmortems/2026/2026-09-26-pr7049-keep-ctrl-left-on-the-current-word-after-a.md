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
source: enriched
---

# fix(editor): keep Ctrl+Left on the current word after a leading mention

[#7049](https://github.com/macro-inc/macro/pull/7049), merged 2026-09-26.

## Symptom

On Linux and Windows, Ctrl+Left jumped to the start of a paragraph that began with a mention instead of stepping back one word.

## Root cause

Lexical dispatched Ctrl+Left as move-to-start, and its rich-text handler pinned the caret to the start of a block with a leading inline decorator.

## Fix

`pluginManager.ts` registers `wordNavigationPlugin` to leave word navigation to the browser on non-Apple platforms. It moves the caret before the mention in the boundary case where the browser cannot cross the chip.

## How it was found

Reproduced in Firefox and Chrome on Linux with a leading noneditable mention.

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/plugins/word-navigation/wordNavigationPlugin.test.ts` checks mention and ordinary text navigation.

## Prior art

None found.

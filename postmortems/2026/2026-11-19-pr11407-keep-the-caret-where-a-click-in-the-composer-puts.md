---
pr: 11407
title: "fix(channels): keep the caret where a click in the composer puts it"
date: 2026-11-19
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/caret.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): keep the caret where a click in the composer puts it

[#11407](https://github.com/macro-inc/macro/pull/11407), merged 2026-11-19.

## Symptom

Clicking elsewhere in an existing channel draft could leave the caret at its previous position.

## Root cause

`MarkdownShell` called `editor.focus()` on desktop clicks. If it ran before Lexical processed `selectionchange`, it wrote the old selection back over the browser's new caret.

## Fix

Avoid refocusing the editor when the click has already placed the caret inside it in `MarkdownShell.tsx`. Preserve the native click selection.

## How it was found

The PR body records measurements using the production channel composer fixture and a three-line draft.

## Prevention

`caret.browser.e2e.ts` checks click positioning in typed and restored drafts.

## Prior art

None found.

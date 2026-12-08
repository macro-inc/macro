---
pr: 11489
title: "fix(editor): keep the caret where a click puts it in Lexical inputs"
date: 2026-11-20
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/universal-input/browser-test/caret.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/contact-directory-fixture.ts"
  - "apps/web/src/features/universal-input/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/caret.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/caret.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/caret.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quick-tap.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PasteNode.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(editor): keep the caret where a click puts it in Lexical inputs

[#11489](https://github.com/macro-inc/macro/pull/11489), merged 2026-11-20.

## Symptom

Clicking into email compose, an event description, or a Universal Input draft could leave typing at the old caret position.

## Root cause

`MarkdownTextarea` called `editor.focus()` on every click. Before the browser's `selectionchange` reached Lexical, that could write the previous selection back.

## Fix

`LexicalMarkdown/utils.ts` provides `focusEditorFromClick`, which skips focusing when the editor already contains focus. `MarkdownTextarea.tsx` and `MarkdownShell.tsx` use that helper.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/caret.browser.e2e.ts` and `apps/web/src/features/universal-input/browser-test/caret.browser.e2e.ts` cover rapid clicks and taps.

## Prior art

- [#11407](https://github.com/macro-inc/macro/pull/11407): Fixed the same selection timing issue in `MarkdownShell`.

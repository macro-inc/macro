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
source: backfilled
---

# fix(editor): keep the caret where a click puts it in Lexical inputs

[#11489](https://github.com/macro-inc/macro/pull/11489), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A click into the text of the email compose body, an event description, or a Universal Input draft could leave the caret where it was. Typing then went to the old spot. These inputs use `MarkdownTextarea`, whose container called `editor.focus()` on every click. That call writes Lexical's stored selection back to the page. If the click event runs before the browser's `selectionchange` task, the stored selection is still the previous caret, and it overwrites the caret the browser just placed. That happens on a trackpad tap-to-click, a quick click, a quick touch tap, or any click while the main thread is busy.

#11407 fixed the same bug in `MarkdownShell`, the shell every message composer uses. This PR applies that fix to the remaining Lexical inputs. Task: https://macro.com/app/task/01a1f4b9-e852-7ddc-9b42-d152acd8fb83

## Fix

```
mousedown ─ browser moves the DOM caret
click ───── focus already in the editor root? ── yes → leave the caret alone
                                               └ no  → editor.focus()  (padding click: restores the caret as before)
selectionchange ─ Lexical stores the new caret
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/universal-input/browser-test/caret.browser.e2e.ts`
- `apps/web/src/features/universal-input/browser-test/contact-directory-fixture.ts`
- `apps/web/src/features/universal-input/browser-test/playwright.config.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/caret.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/caret.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/caret.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/quick-tap.ts`

## Prior art

_not recorded_

---
pr: 12226
title: "fix(markdown): stop unfocused editors taking focus from other fields"
date: 2026-12-02
area: "markdown"
crates:
  - "web"
paths:
  - ".agents/rules/web/lexical-nodes.md"
  - "apps/web/AGENTS.md"
  - "apps/web/patches/lexical-0.45.0.patch"
  - "apps/web/src/features/block-md/component/TitleEditor.tsx"
  - "apps/web/src/features/block-md/component/title-navigation.ts"
  - "apps/web/src/features/block-md/plugins/keyboardNavigation.ts"
  - "apps/web/src/features/channel/Input/browser-test/add-menu-focus.browser.e2e.ts"
  - "apps/web/src/features/database-query/database-query.test.tsx"
  - "apps/web/src/features/database-query/database-query.tsx"
  - "apps/web/src/features/database-query/views/live-question.test.tsx"
  - "apps/web/src/features/database-query/views/live-question.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/focus-guard.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/focus-guard.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/focus-guard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseQuery.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/draft-question-open.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/bridge.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/commands.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/decorators.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/fixture.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/focus.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/fuzz.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/knobs.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/actions/actions.ts"
  - "bun.lock"
  - "docs/agent-guide/documents.md"
  - "nix-support/node_modules-hashes.json"
  - "package.json"
severity: user-facing
source: backfilled
---

# fix(markdown): stop unfocused editors taking focus from other fields

[#12226](https://github.com/macro-inc/macro/pull/12226), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Follow-up to #12186. Lexical keeps a blurred editor's selection and, on any
update that changes nodes, writes it back into the page; in Chrome a selection
placed in an unfocused contenteditable takes focus. #12186 removed the picture
writes that did this while someone typed in another split, but any other
update to a document (a collaborator's edit cascading into a plugin or
decorator write, whatever tags it carries) could still take the keyboard from
another pane's field. Task: https://macro.com/app/task/01a21334-64a2-75cd-9742-1685c07edad9

## Fix

```
update commits ──▶ $updateDOMSelection
                     │
   focus in another text field (input, textarea, other contenteditable)
   and not editor.focus()?  ── yes ──▶ skip: no DOM selection, no focus move
                     │ no
                     ▼
   Lexical as before (buttons, menus, the page body still hand focus to the editor)
```

Guarding every update was considered and rejected: about a dozen flows (selection
popup Bold/Italic, link and equation prompts, composer + menu Mention, card and
code-block actions) rely on Lexical's write to move focus from a button or menu
into the editor. Guarding only text fields keeps them as they are.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/add-menu-focus.browser.e2e.ts`
- `apps/web/src/features/database-query/database-query.test.tsx`
- `apps/web/src/features/database-query/views/live-question.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/focus-guard.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/focus-guard.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/focus-guard.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/fuzz/focus.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/fuzz/fuzz.browser.e2e.ts`

## Prior art

_not recorded_

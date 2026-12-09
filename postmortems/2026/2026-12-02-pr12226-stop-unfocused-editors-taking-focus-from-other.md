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
source: enriched
---

# fix(markdown): stop unfocused editors taking focus from other fields

[#12226](https://github.com/macro-inc/macro/pull/12226), merged 2026-12-02.

## Symptom

A background markdown edit could take keyboard focus from a text field in another pane.

## Root cause

Lexical wrote a blurred editor's saved selection into the DOM during updates. Chromium then focused that editable.

## Fix

Patch Lexical to skip background DOM selection writes while another text field has focus. Focus the intended target explicitly before title navigation sets its caret.

## How it was found

_not recorded_

## Prevention

`focus-guard.browser.e2e.ts` exercises cross-field focus protection and explicit focus behavior.

## Prior art

- [#12186](https://github.com/macro-inc/macro/pull/12186): addressed focus theft from background picture updates.

---
pr: 8759
title: "fix(composer): open typeahead menus where their whole list fits"
date: 2026-10-24
area: "composer"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/ActionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/EmojiMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/SkillsMenu/SkillsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/SnippetsMenu/SnippetsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/TagsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/floatWithSelection.ts"
severity: user-facing
source: enriched
---

# fix(composer): open typeahead menus where their whole list fits

[#8759](https://github.com/macro-inc/macro/pull/8759), merged 2026-10-24.

## Symptom

On phones, typeahead menus could open over the dock and shrink to show only a row or two.

## Root cause

The positioning helper chose a side from the initial measured height. A short temporary result fit below the caret, then the size middleware constrained the full list there.

## Fix

The shared `floatWithSelection.ts` accepts the full menu height and chooses a side from available space. Actions, Emoji, Mentions, Skills, Snippets, and Tags supply their intended heights.

## How it was found

A touch viewport trace showed the actions menu first measuring a no-results row, then shrinking after filtering settled.

## Prevention

The Lexical Markdown directive's `browser-test/playwright.config.ts` runs coverage for placement above and below the caret.

## Prior art

None found.

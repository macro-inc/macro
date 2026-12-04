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
source: backfilled
---

# fix(composer): open typeahead menus where their whole list fits

[#8759](https://github.com/macro-inc/macro/pull/8759), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

On phones some composer menus opened below the caret, over the dock, and shrank instead of opening above the composer. The DM composer's `/` menu showed about one row ("Normal Text" and the top of "Heading 1"). The agent composer's `/` and `:` menus covered the composer's own toolbar, and a one-row "No results" `@` menu landed below too. The `@` and `:` menus usually opened above, as they should.

Traced on dev at 390×844 with touch:

- `floatWithSelection` picks the side once, when a menu mounts, by flipping only if the menu overflows below at that moment.
- The `/` menu mounts before its list is right. It filters from a debounced copy of the search term, which still holds the previous session's term, so its first render is one "No results" row (31px). That row fits in the roughly 70px under the caret, so the menu stays below.
- When the full list arrives, the size middleware shrinks it to that space instead of flipping (44px of content).
- The menus keep the last available height in component state, so the next open starts capped at 44px and stays below as well.

## Fix

`floatWithSelection` takes an optional `fullHeight`: the menu's height with its whole list. The menu opens below the caret when that height fits there, and above when there's more room above. If the menu renders taller than that (the `@` menu's grouped desktop view), its rendered height is used instead. The two sides are measured with floating-ui's `size` middleware and the same keyboard- and safe-area-aware padding the flip already used.

The side therefore no longer depends on whatever a menu happens to render first. It also stays put while typing narrows the list, as the `@` menu already did. The composer menus that shrink to fit pass their content cap plus panel padding:

| Menu | `fullHeight` |
| --- | --- |
| `/` actions, `@` mentions, snippets, tags | 256 + 18 |
| Skills and agent commands | 256 or 384 + 58 |
| `:` emoji | 7 rows + 12 |

The selection toolbars, the link, table and equation menus, the GIF picker and the tags follow-up picker (both full at mount and never shrinking) keep the old flip.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/composer-menu.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test/playwright.config.ts`

## Prior art

_not recorded_

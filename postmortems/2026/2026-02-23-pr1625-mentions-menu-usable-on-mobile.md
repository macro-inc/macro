---
pr: 1625
title: "fix: mentions menu usable on mobile"
date: 2026-02-23
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/useAppSquishHandlers.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/ActionsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/EmojiMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/directive/floatWithElement.ts"
  - "js/app/packages/core/component/LexicalMarkdown/directive/floatWithSelection.ts"
  - "js/app/packages/core/component/LexicalMarkdown/directive/iosFloatingMiddleware.ts"
  - "js/app/packages/core/mobile/safeAreaInsets.ts"
  - "js/app/packages/core/mobile/virtualKeyboard.ts"
severity: user-facing
source: enriched
---

# fix: mentions menu usable on mobile

[#1625](https://github.com/macro-inc/macro/pull/1625), merged 2026-02-23.

## Symptom

The Markdown mentions menu could extend into the space occupied by the mobile keyboard.

## Root cause

The Lexical floating menu placement did not receive the keyboard height or use it to constrain menu space.

## Fix

Record keyboard heights in `useAppSquishHandlers.ts` and clear them when the keyboard hides. Update the Lexical floating directives and menus to account for iOS safe padding and available height.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1029](https://github.com/macro-inc/macro/pull/1029): Earlier work on the mobile keyboard's effect on app layout touched the same keyboard handling.

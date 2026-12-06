---
pr: 3055
title: "fix[mobile]: fix mentions, emojis, actions menus"
date: 2026-05-04
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/ActionsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/EmojiMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: fix mentions, emojis, actions menus

[#3055](https://github.com/macro-inc/macro/pull/3055), merged 2026-05-04.

## Symptom

The Markdown action, emoji, and mention menus did not handle mobile taps correctly.

## Root cause

Touch starts inside the menu surfaces bubbled, and emoji items did not suppress normal mouse-up and click behavior.

## Fix

`ActionsMenu.tsx`, `EmojiMenu.tsx`, and `MentionsMenu.tsx` stop touch-start propagation. Emoji rows also prevent default behavior and stop propagation on mouse-up and click.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1625](https://github.com/macro-inc/macro/pull/1625): Addressed touch interaction in the same mention menu.

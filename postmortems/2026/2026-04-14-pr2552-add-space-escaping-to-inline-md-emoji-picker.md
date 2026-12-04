---
pr: 2552
title: "fix(md): add space escaping to inline md emoji picker"
date: 2026-04-14
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/EmojiMenu.tsx"
severity: user-facing
source: enriched
---

# fix(md): add space escaping to inline md emoji picker

[#2552](https://github.com/macro-inc/macro/pull/2552), merged 2026-04-14.

## Symptom

_not recorded_

## Root cause

The inline markdown emoji menu had no state for distinguishing a space in a query from
spaces used to leave the menu.

## Fix

`js/app/packages/core/component/LexicalMarkdown/component/menu/EmojiMenu.tsx` tracks
consecutive spaces and resets the state when text changes. The space handler closes at
the start or on a third consecutive space, and otherwise lets the key through.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

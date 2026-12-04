---
pr: 4637
title: "fix(emoji): scroll selected emoji into view on arrow-key navigation"
date: 2026-07-08
area: "emoji"
crates: []
paths:
  - "js/app/packages/core/component/Emoji/EmojiSelector.tsx"
severity: user-facing
source: enriched
---

# fix(emoji): scroll selected emoji into view on arrow-key navigation

[#4637](https://github.com/macro-inc/macro/pull/4637), merged 2026-07-08.

## Symptom

Arrow navigation could select an emoji outside the visible scroll area. Changing the filter could keep an index that now identified a different emoji.

## Root cause

`EmojiSelector.tsx` updated the selection index without scrolling the selected button into view or resetting the index on search changes.

## Fix

`EmojiSelector` scrolls the selected button into view using `block: 'nearest'` and resets the index when the search filter changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1887](https://github.com/macro-inc/macro/pull/1887): Earlier fix resetting the emoji selector's scroll offset on search.

---
pr: 4637
title: "fix(emoji): scroll selected emoji into view on arrow-key navigation"
date: 2026-07-08
area: "emoji"
crates: []
paths:
  - "js/app/packages/core/component/Emoji/EmojiSelector.tsx"
severity: user-facing
source: backfilled
---

# fix(emoji): scroll selected emoji into view on arrow-key navigation

[#4637](https://github.com/macro-inc/macro/pull/4637), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Arrow-key navigation in the emoji reaction picker now scrolls the selected emoji into view. Also resets the keyboard selection when the search filter changes so a stale index does not point at a different emoji.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 1887
title: "fix(chat): reset scroll on emoji selector on search input change"
date: 2026-03-11
area: "chat"
crates: []
paths:
  - "js/app/packages/core/component/Emoji/EmojiSelector.tsx"
severity: user-facing
source: enriched
---

# fix(chat): reset scroll on emoji selector on search input change

[#1887](https://github.com/macro-inc/macro/pull/1887), merged 2026-03-11.

## Symptom

Searching in the emoji picker could leave the list scrolled partway down.

## Root cause

`EmojiSelector.tsx` did not reset the list's scroll offset when the search changed.

## Fix

`EmojiSelector` keeps a reference to the scrollable listbox and sets `scrollTop` to zero on search changes. The listbox also disables scroll anchoring.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

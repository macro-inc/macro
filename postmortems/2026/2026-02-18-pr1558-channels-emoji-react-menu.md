---
pr: 1558
title: "fix[channels]: emoji react menu"
date: 2026-02-18
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/ActionMenu.tsx"
  - "js/app/packages/core/component/Emoji/EmojiSelector.tsx"
  - "js/app/packages/core/component/Message.tsx"
severity: user-facing
source: enriched
---

# fix[channels]: emoji react menu

[#1558](https://github.com/macro-inc/macro/pull/1558), merged 2026-02-18.

## Symptom

Channel reaction controls could disappear when the pointer left a message for its emoji
picker.

## Root cause

`js/app/packages/core/component/Message.tsx` rendered hover actions only while the row
itself was hovered.

## Fix

`js/app/packages/block-channel/component/Message/ActionMenu.tsx` controls a portalled
emoji popover and reports when it opens or closes. The message row also renders actions
while its caller requests hover, and `EmojiSelector.tsx` uses Enter for keyboard
selection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

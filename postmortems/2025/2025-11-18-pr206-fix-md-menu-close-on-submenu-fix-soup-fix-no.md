---
pr: 206
title: "fix(md): fix md menu close on submenu, fix(soup): fix no focus events for checkbox clicks"
date: 2025-11-18
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/FormatTools.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/block-md/component/MarkdownPopup.tsx"
  - "js/app/packages/core/component/GeneralizedPopup/Popup.tsx"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix(md): fix md menu close on submenu, fix(soup): fix no focus events for checkbox clicks

[#206](https://github.com/macro-inc/macro/pull/206), merged 2025-11-18.

## Symptom

The Markdown formatting popup closed when focus moved into a submenu. Clicking a Soup checkbox interfered with row focus handling.

## Root cause

`MarkdownPopup.tsx` hid the popup on editor focus-out regardless of destination. `EntityWithEverything.tsx` attached navigation handlers without checking the event target.

## Fix

`MarkdownPopup.tsx` now checks whether the new focus target is inside the menu and closes the popup on `NODE_TRANSFORM`. `EntityWithEverything.tsx` checks for a descendant marked `data-blocks-navigation` before running the row click handlers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#74](https://github.com/macro-inc/macro/pull/74): Adjusted mouse-down handling in Soup to preserve focus.

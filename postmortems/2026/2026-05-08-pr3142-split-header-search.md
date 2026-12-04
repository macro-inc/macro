---
pr: 3142
title: "fix(ui): split header / search"
date: 2026-05-08
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/component/settings/Appearance.tsx"
  - "js/app/packages/app/component/settings/Shortcuts.tsx"
  - "js/app/packages/app/component/settings/Team.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
  - "js/app/packages/app/component/split-layout/utils/createHeaderCollapser.ts"
  - "js/app/packages/theme/components/ThemeEditorAdvanced.tsx"
  - "js/app/packages/ui/components/Keyboard.tsx"
  - "js/app/packages/ui/components/Panel.tsx"
  - "js/app/packages/ui/components/Scroll.tsx"
  - "js/app/packages/ui/index.ts"
severity: user-facing
source: enriched
---

# fix(ui): split header / search

[#3142](https://github.com/macro-inc/macro/pull/3142), merged 2026-05-08.

## Symptom

The unified-list header search had a fixed-width field that could wrap its input.

## Root cause

The header used a `w-60` wrapper in `soup-view.tsx`, and `SoupSearchbar` did not constrain the editable content to one line.

## Fix

Let the search wrapper grow and keep query content on one line in `soup-view-search-bar.tsx`. Restyle the shortcut hint and hide it during focus, and update the split header and settings panel layouts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

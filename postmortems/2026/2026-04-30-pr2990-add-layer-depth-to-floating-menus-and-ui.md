---
pr: 2990
title: "fix(style): add layer depth to floating menus and ui"
date: 2026-04-30
area: "style"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitDrawer.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitFileMenu.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-canvas/component/FileSelector.tsx"
  - "js/app/packages/block-md/component/FormatTools.tsx"
  - "js/app/packages/block-md/component/MarkdownPopup.tsx"
  - "js/app/packages/block-project/component/ProjectCreateMenu.tsx"
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/ActionsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/theme.ts"
  - "js/app/packages/core/component/Menu.tsx"
  - "js/app/packages/core/component/Toast/Toast.tsx"
  - "js/app/packages/core/component/Tooltip.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
  - "js/app/packages/ui/components/Button.tsx"
severity: user-facing
source: enriched
---

# fix(style): add layer depth to floating menus and ui

[#2990](https://github.com/macro-inc/macro/pull/2990), merged 2026-04-30.

## Symptom

_not recorded_

## Root cause

Floating controls used independent z-index classes without the shared layer-depth component.

## Fix

Filter chips, the sort dropdown, and filter submenus wrap their floating content in `Layer` with an explicit depth. `InteractiveOnboarding.tsx` also supplies `depth={1}` to its panel.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2863](https://github.com/macro-inc/macro/pull/2863): Earlier work on the shared panel primitive used by these UI surfaces.

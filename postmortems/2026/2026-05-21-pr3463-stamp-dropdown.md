---
pr: 3463
title: "fix(ui): stamp dropdown"
date: 2026-05-21
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/group-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-entity-actions-menu.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-entity-context-menu.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-create-button.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitFileMenu.tsx"
  - "js/app/packages/block-canvas/component/FileSelector.tsx"
  - "js/app/packages/block-canvas/component/MediaSelector.tsx"
  - "js/app/packages/block-canvas/component/ToolBar.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/ComposeToolbar.tsx"
  - "js/app/packages/block-md/component/DispatchAgentMenu.tsx"
  - "js/app/packages/block-md/component/FormatTools.tsx"
  - "js/app/packages/block-md/component/MediaSelector.tsx"
  - "js/app/packages/block-project/component/ProjectCreateMenu.tsx"
  - "js/app/packages/channel/Call/CallControls/CallControlButtonWithDropdown.tsx"
  - "js/app/packages/channel/Call/CallControls/CallControlsDefaultAndPanelRow.tsx"
  - "js/app/packages/channel/Call/CallControls/CallControlsPanelSmallRow.tsx"
  - "js/app/packages/channel/Call/CallDeviceList.tsx"
  - "js/app/packages/core/component/AI/component/input/ModelSelector.tsx"
  - "js/app/packages/core/component/ContextMenu.tsx"
  - "js/app/packages/core/component/ImageGalleryPreview.tsx"
  - "js/app/packages/core/component/ImagePreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/accessory/CodeBoxAccessory.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MediaButtons.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/TableActionMenu.tsx"
  - "js/app/packages/core/component/SlidableNumberInput.tsx"
  - "js/app/packages/core/component/TabsInsetDropdown.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
  - "js/app/packages/core/internal/App.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-row.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
  - "js/app/packages/ui/components/Dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(ui): stamp dropdown

[#3463](https://github.com/macro-inc/macro/pull/3463), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Migrate dropdown consumers, including the canvas file selector, to the shared `ui/components/Dropdown.tsx` API. Move the context-menu exports from `core/component/Menu.tsx` to `ContextMenu.tsx` and update callers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

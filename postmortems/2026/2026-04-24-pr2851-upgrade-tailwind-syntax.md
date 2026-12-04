---
pr: 2851
title: "fix(ui): upgrade tailwind syntax"
date: 2026-04-24
area: "ui"
crates: []
paths:
  - "js/app/package.json"
  - "js/app/packages/app/component/BetaTooltip.tsx"
  - "js/app/packages/app/component/CustomCursorTest.tsx"
  - "js/app/packages/app/component/EntityModal/EntityModal.tsx"
  - "js/app/packages/app/component/EntityModal/MoveToProjectView.tsx"
  - "js/app/packages/app/component/EntityModal/RenameView.tsx"
  - "js/app/packages/app/component/EntitySelectionToolbarModal.tsx"
  - "js/app/packages/app/component/FileDropZoneModal.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/PropertyDisplayControl.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterAction.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterProperty.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueBoolean.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueDateMulti.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueEntity.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueNumberMulti.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueSelect.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueSelectMulti.tsx"
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/invite-modal.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkDeleteView.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkMoveToProjectView.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkRenameEntitiesView.tsx"
  - "js/app/packages/app/component/command/CommandItem.tsx"
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/interactive-onboarding/OnboardingEntityList.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/command-k.tsx"
  - "js/app/packages/app/component/mobile/EntityRow.tsx"
  - "js/app/packages/app/component/mobile/MobileSearch.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/NewCallButton.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/button.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/filter-primitives.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/paywall/Paywall.tsx"
  - "js/app/packages/app/component/property-edit-modal/PropertyEditorModal.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/app/component/settings/Team.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitContainer.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitDrawer.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitFileMenu.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitLabel.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitTabs.tsx"
  - "js/app/packages/app/component/split-layout/mobile/MobileSwipeBackContainer.tsx"
  - "js/app/packages/block-automation/component/Automation.tsx"
  - "js/app/packages/block-automation/component/AutomationPromptEditor.tsx"
  - "js/app/packages/block-automation/component/AutomationRenameModal.tsx"
  - "js/app/packages/block-call/component/CallTranscript.tsx"
  - "js/app/packages/block-canvas/component/CenterContents.tsx"
  - "js/app/packages/block-canvas/component/FloatingMenu.tsx"
  - "js/app/packages/block-canvas/component/Swatch.tsx"
  - "js/app/packages/block-channel/component/Top.tsx"
  - "js/app/packages/block-code/component/CodeFileTypeChip.tsx"
  - "js/app/packages/block-email/component/AttachMenu.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/TopBar.tsx"
  - "js/app/packages/block-email/component/compose/ComposeBody.tsx"
  - "js/app/packages/block-email/component/compose/ComposeToolbar.tsx"
  - "js/app/packages/block-email/component/date-selector.tsx"
  - "js/app/packages/block-email/component/email-date-selector.tsx"
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/block-md/component/DispatchAgentMenu.tsx"
  - "js/app/packages/block-md/component/FindAndReplace.tsx"
  - "js/app/packages/block-md/component/InstructionsEditor.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/block-md/component/MarkdownPopup.tsx"
  - "js/app/packages/block-md/component/TaskDiscussion.tsx"
  - "js/app/packages/block-pdf/component/PDFPopup.tsx"
  - "js/app/packages/block-unknown/component/Block.tsx"
  - "js/app/packages/block-video/component/Block.tsx"
  - "js/app/packages/channel/Channel/ThreadList.tsx"
  - "js/app/packages/channel/Input/Attachments.tsx"
  - "js/app/packages/channel/Input/ChannelInputContainer.tsx"
  - "js/app/packages/channel/Input/DropOverlay.tsx"
  - "js/app/packages/channel/Input/Editor.tsx"
  - "js/app/packages/channel/Input/SendAction.tsx"
  - "js/app/packages/channel/Message/ChannelMessage.tsx"
  - "js/app/packages/channel/Message/Content.tsx"
  - "js/app/packages/channel/Message/EmojiReactionPopover.tsx"
  - "js/app/packages/channel/Message/MessageFlag.tsx"
  - "js/app/packages/channel/Message/SenderIcon.tsx"
  - "js/app/packages/channel/Thread/ThreadCollapsedIndicator.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyAuthor.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyButton.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyRailDecorations.tsx"
  - "js/app/packages/channel/Thread/ThreadTypingIndicator.tsx"
  - "js/app/packages/core/comments/Comment.tsx"
  - "js/app/packages/core/comments/Inputs.tsx"
  - "js/app/packages/core/comments/MessageTopRow.tsx"
  - "js/app/packages/core/comments/MinimizedThreads.tsx"
  - "js/app/packages/core/comments/Thread.tsx"
paths_total: 187
severity: user-facing
source: enriched
---

# fix(ui): upgrade tailwind syntax

[#2851](https://github.com/macro-inc/macro/pull/2851), merged 2026-04-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`js/app/package.json` upgrades Tailwind and its Vite plugin to 4.2.4. Components including `BetaTooltip.tsx`, `CustomCursorTest.tsx`, and `EntityModal.tsx` migrate utility syntax for z-index, custom properties, and pixel offsets.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2836](https://github.com/macro-inc/macro/pull/2836): Earlier cleanup of Tailwind warnings in overlapping UI files.

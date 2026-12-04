---
pr: 3064
title: "fix(ui): kill bracket even more. replace with add bg-active"
date: 2026-05-05
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/EntityModal/MoveToProjectView.tsx"
  - "js/app/packages/app/component/EntityModal/RenameView.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/SimpleDropdown.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkRenameEntitiesView.tsx"
  - "js/app/packages/app/component/interactive-onboarding/components-lib.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/invite-team.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/welcome.tsx"
  - "js/app/packages/app/component/ios-share-sheet/IosShareSheet.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/button.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/property-edit-modal/PropertyEditorModal.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/app/component/settings/Team.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitContainer.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitTabs.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/app/index.tsx"
  - "js/app/packages/block-automation/component/AutomationRenameModal.tsx"
  - "js/app/packages/block-canvas/component/CanvasRenderer.tsx"
  - "js/app/packages/block-chat/component/Block.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Block.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
  - "js/app/packages/block-email/component/compose/ComposeRecipients.tsx"
  - "js/app/packages/block-email/component/compose/ComposeToolbar.tsx"
  - "js/app/packages/block-md/component/Block.tsx"
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/block-md/component/History.tsx"
  - "js/app/packages/block-pdf/component/PageNumberInput.tsx"
  - "js/app/packages/block-project/component/ProjectCreateMenu.tsx"
  - "js/app/packages/channel/Call/CallDeviceList.tsx"
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Input/Footer.tsx"
  - "js/app/packages/channel/Message/ActionMenu.tsx"
  - "js/app/packages/channel/Message/Attachments.tsx"
  - "js/app/packages/channel/Participants/ParticipantsAddPanel.tsx"
  - "js/app/packages/channel/Thread/ThreadCollapsedIndicator.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyButton.tsx"
  - "js/app/packages/core/component/FormControls/DeprecatedButton.tsx"
  - "js/app/packages/core/component/FormControls/MiniToggleSwitch.tsx"
  - "js/app/packages/core/component/FormControls/SegmentControls.tsx"
  - "js/app/packages/core/component/FormControls/ToggleButton.tsx"
  - "js/app/packages/core/component/FormControls/ToggleSwitch.tsx"
  - "js/app/packages/core/component/ForwardToChannel.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DateMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/GroupMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownVideo.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/Snapshot.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/UnknownMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/UserMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/misc/MentionsTextarea.tsx"
  - "js/app/packages/core/component/Menu.tsx"
  - "js/app/packages/core/component/Message.tsx"
  - "js/app/packages/core/component/Properties/component/modal/SelectPropertyModal.tsx"
  - "js/app/packages/core/component/Properties/component/panel/PropertyLabel.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
  - "js/app/packages/core/internal/PixelArtIconDemo.tsx"
  - "js/app/packages/entity/src/components/CollapsibleList.tsx"
  - "js/app/packages/entity/src/components/MultiSelectCheckbox.tsx"
  - "js/app/packages/ui/components/Button.tsx"
severity: user-facing
source: enriched
---

# fix(ui): kill bracket even more. replace with add bg-active

[#3064](https://github.com/macro-inc/macro/pull/3064), merged 2026-05-05.

## Symptom

UI controls still showed bracket-based focus styling.

## Root cause

Components including the rename views and launcher explicitly used bracket focus utilities.

## Fix

Use active backgrounds for focused inputs and actionable items in components such as `RenameView.tsx`, `BulkRenameEntitiesView.tsx` and `Launcher.tsx`. Remove obsolete bracket utilities from the affected wrappers and controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

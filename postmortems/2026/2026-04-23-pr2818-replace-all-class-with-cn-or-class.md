---
pr: 2818
title: "fix(ui): replace all class={``} with cn() or class=\"\""
date: 2026-04-23
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/CustomCursorTest.tsx"
  - "js/app/packages/app/component/EntityModal/EntityModal.tsx"
  - "js/app/packages/app/component/EntityModal/MoveToProjectView.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/PropertyFilterControl.tsx"
  - "js/app/packages/app/component/auth/Shared.tsx"
  - "js/app/packages/app/component/auth/VerifyForm.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkMoveToProjectView.tsx"
  - "js/app/packages/app/component/paywall/PaywallComponent.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/component/settings/Shortcuts.tsx"
  - "js/app/packages/block-canvas/component/CanvasController.tsx"
  - "js/app/packages/block-canvas/component/CanvasRenderer.tsx"
  - "js/app/packages/block-canvas/component/FloatingMenu.tsx"
  - "js/app/packages/block-canvas/component/Swatch.tsx"
  - "js/app/packages/block-canvas/component/ToolBar.tsx"
  - "js/app/packages/block-canvas/component/edges/Line.tsx"
  - "js/app/packages/block-canvas/component/nodes/BaseCanvasRectangle.tsx"
  - "js/app/packages/block-canvas/component/nodes/EntityMention.tsx"
  - "js/app/packages/block-canvas/component/nodes/Pencil.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-md/component/FindAndReplace.tsx"
  - "js/app/packages/block-md/component/MarkdownPopup.tsx"
  - "js/app/packages/block-pdf/component/Block.tsx"
  - "js/app/packages/block-pdf/component/DefinitionLookup/DefinitionsAccordion.tsx"
  - "js/app/packages/block-pdf/component/Document.tsx"
  - "js/app/packages/block-pdf/component/PageNumberInput.tsx"
  - "js/app/packages/block-pdf/component/PageOverlay.tsx"
  - "js/app/packages/block-pdf/component/SimpleSearch.tsx"
  - "js/app/packages/block-pdf/component/UserHighlight.tsx"
  - "js/app/packages/block-pdf/component/placeables/FreeCommentPlaceable.tsx"
  - "js/app/packages/block-pdf/component/placeables/TextBox.tsx"
  - "js/app/packages/block-project/component/ProjectCreateMenu.tsx"
  - "js/app/packages/block-theme/components/ThemeList.tsx"
  - "js/app/packages/channel/Attachments/SectionHeader.tsx"
  - "js/app/packages/channel/Call/CallOverlay.tsx"
  - "js/app/packages/channel/Channel/ScrollToBottomOverlay.tsx"
  - "js/app/packages/channel/Participants/ChannelParticipantsTab.tsx"
  - "js/app/packages/core/comments/MessageTopRow.tsx"
  - "js/app/packages/core/component/AI/component/InlineAi.tsx"
  - "js/app/packages/core/component/AI/component/debug/Component.tsx"
  - "js/app/packages/core/component/AI/component/debug/HttpStream.tsx"
  - "js/app/packages/core/component/AI/component/debug/stream/StreamStatus.tsx"
  - "js/app/packages/core/component/AI/component/debug/util.tsx"
  - "js/app/packages/core/component/AI/component/tool/email/ChatCompose.tsx"
  - "js/app/packages/core/component/BozzyBracket.tsx"
  - "js/app/packages/core/component/CustomScrollbar.tsx"
  - "js/app/packages/core/component/DeprecatedIconButton.tsx"
  - "js/app/packages/core/component/DeprecatedTextButton.tsx"
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/core/component/Editable.tsx"
  - "js/app/packages/core/component/EditableField.tsx"
  - "js/app/packages/core/component/Emoji/EmojiButton.tsx"
  - "js/app/packages/core/component/Emoji/EmojiSelector.tsx"
  - "js/app/packages/core/component/FileList/ExplorerSpacer.tsx"
  - "js/app/packages/core/component/FileList/HoverButtonWrapper.tsx"
  - "js/app/packages/core/component/FileList/TruncatedText.tsx"
  - "js/app/packages/core/component/FileTypeChip.tsx"
  - "js/app/packages/core/component/FormControls/ToggleButton.tsx"
  - "js/app/packages/core/component/ForwardToChannel.tsx"
  - "js/app/packages/core/component/GlobalNotificationBell.tsx"
  - "js/app/packages/core/component/ImageGalleryPreview.tsx"
  - "js/app/packages/core/component/ImagePreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/collaboration/remote-cursor.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/accessory/CodeBoxAccessory.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/Highlights.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/LinkWithPreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/debug/LexicalStateDebugger.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/debug/MarkdownParseTestPage.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/Equation.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/GroupMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/UserMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/GenerateMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/misc/MentionsTextarea.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlight.tsx"
  - "js/app/packages/core/component/Link.tsx"
  - "js/app/packages/core/component/Menu.tsx"
  - "js/app/packages/core/component/Message.tsx"
  - "js/app/packages/core/component/Modal.tsx"
  - "js/app/packages/core/component/Notifications.tsx"
  - "js/app/packages/core/component/OldMenu.tsx"
  - "js/app/packages/core/component/ProfilePicture.tsx"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyDateSelector.tsx"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyOptionSelector.tsx"
  - "js/app/packages/core/component/Properties/component/panel/PropertyLabel.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
  - "js/app/packages/core/component/SlidableNumberInput.tsx"
  - "js/app/packages/core/component/TopBar/Bar.tsx"
severity: user-facing
source: enriched
---

# fix(ui): replace all class={``} with cn() or class=""

[#2818](https://github.com/macro-inc/macro/pull/2818), merged 2026-04-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Components across `js/app/packages` replace class template literals with static strings or `cn()`. Conditional classes use boolean expressions where applicable.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

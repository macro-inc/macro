---
pr: 2191
title: "fix(analytics): prevent posthog capture of certain elements"
date: 2026-03-25
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitLabel.tsx"
  - "js/app/packages/block-channel/component/AttachMenu.tsx"
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/block-channel/component/Compose.tsx"
  - "js/app/packages/block-channel/component/Message/MessageAttachments.tsx"
  - "js/app/packages/block-channel/component/TaskPreviewRow.tsx"
  - "js/app/packages/block-channel/component/Top.tsx"
  - "js/app/packages/block-email/component/AttachmentPill.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/block-email/component/TopBar.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/block-md/component/TitleEditor.tsx"
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Input/Attachments.tsx"
  - "js/app/packages/channel/Input/Editor.tsx"
  - "js/app/packages/channel/Message/ChannelMessage.tsx"
  - "js/app/packages/channel/Thread/ChannelThread.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionsMenuItem.tsx"
  - "js/app/packages/core/component/Message.tsx"
  - "js/app/packages/core/component/Properties/component/panel/PropertyRow.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
  - "js/app/packages/core/component/TabContent.tsx"
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
  - "js/app/packages/entity/src/extractors-search/search-content-hit-row.tsx"
  - "js/app/packages/entity/src/extractors-search/search-location.tsx"
severity: user-facing
source: backfilled
---

# fix(analytics): prevent posthog capture of certain elements

[#2191](https://github.com/macro-inc/macro/pull/2191), merged 2026-03-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR adds the Posthog `ph-no-capture` class to many elements that display sensitive information that we don't want to be captured.

This is just a first pass and there are definitely other places to cover. But for now, this handles a good chunk including channels (new & old), email, documents, soup, and settings

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

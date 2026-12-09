---
pr: 3311
title: "fix(ui): scroll bars, border radius, panels"
date: 2026-05-15
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/FatalError.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/app-sidebar/invite-modal.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkEditEntityModal.tsx"
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/macro-mcp-setup-modal/MacroMcpSetupModal.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/NewCallButton.tsx"
  - "js/app/packages/app/component/paywall/Paywall.tsx"
  - "js/app/packages/app/component/property-edit-modal/PropertyEditorModal.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/component/settings/Team.tsx"
  - "js/app/packages/app/component/split-layout/components/PopoverSplitRenderer.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitContainer.tsx"
  - "js/app/packages/block-automation/component/AutomationComposer.tsx"
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
  - "js/app/packages/block-project/component/ProjectCreateMenu.tsx"
  - "js/app/packages/channel/Attachments/AttachmentEntityList.tsx"
  - "js/app/packages/channel/Attachments/ChannelAttachmentsTab.tsx"
  - "js/app/packages/channel/Attachments/MediaGallery.tsx"
  - "js/app/packages/channel/Attachments/SectionHeader.tsx"
  - "js/app/packages/channel/Attachments/Skeletons.tsx"
  - "js/app/packages/channel/Channel/ThreadList.tsx"
  - "js/app/packages/channel/Participants/ChannelParticipantsTab.tsx"
  - "js/app/packages/channel/Participants/ParticipantsList.tsx"
  - "js/app/packages/channel/Participants/ParticipantsListItem.tsx"
  - "js/app/packages/channel/Participants/ParticipantsSearchInput.tsx"
  - "js/app/packages/core/component/AI/component/input/useAiDataConsent.tsx"
  - "js/app/packages/core/component/Properties/component/modal/CreatePropertyModal.tsx"
  - "js/app/packages/core/component/Properties/component/modal/SelectPropertyModal.tsx"
  - "js/app/packages/core/component/Properties/component/panel/PropertyLabel.tsx"
  - "js/app/packages/ui/components/Surface.tsx"
severity: user-facing
source: enriched
---

# fix(ui): scroll bars, border radius, panels

[#3311](https://github.com/macro-inc/macro/pull/3311), merged 2026-05-15.

## Symptom

_not recorded_

## Root cause

Some panels relied on shared styling for their corner radius while others set it locally, and the team member list needed its own scroll target.

## Fix

Apply rounded corners explicitly to dialogs and split panels, including `SplitContainer.tsx`. In `settings/Team.tsx`, attach scrolling to the virtualized member list and update row styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

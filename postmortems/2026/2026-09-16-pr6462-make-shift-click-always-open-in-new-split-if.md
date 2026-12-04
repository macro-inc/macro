---
pr: 6462
title: "fix(ux): make shift click always open in new split if possible"
date: 2026-09-16
area: "ux"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/side-panel/FileSidePanelSections.tsx"
  - "apps/web/src/features/agents-view/components/AgentResourceList.tsx"
  - "apps/web/src/features/block-automation/component/Automation.tsx"
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingParticipants.tsx"
  - "apps/web/src/features/block-canvas/component/nodes/EntityMention.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/channel/Attachments/AttachmentEntityList.tsx"
  - "apps/web/src/features/channel/Attachments/AttachmentEntityRow.tsx"
  - "apps/web/src/features/channel/Attachments/ChannelAttachmentEntitySection.tsx"
  - "apps/web/src/features/channel/Call/InCallPanel/InCallParticipantsListPopover.tsx"
  - "apps/web/src/features/channel/Participants/ChannelParticipantsTab.tsx"
  - "apps/web/src/features/channel/Participants/ParticipantsList.tsx"
  - "apps/web/src/features/channel/Participants/ParticipantsListItem.tsx"
  - "apps/web/src/features/companies/Company/CompanyContactsSection.tsx"
  - "apps/web/src/features/contacts/Contact/ContactMetadataSection.tsx"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/home/home-hub.tsx"
  - "apps/web/src/features/home/home-recent-sessions.test.tsx"
  - "apps/web/src/features/home/home-recent-sessions.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ListEntities.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ReadProject.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Search.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/SendEmail.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/TextEditorCodeExecution.tsx"
  - "apps/web/src/lib/core/component/DetailsDrawer.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/References.tsx"
  - "apps/web/src/lib/core/component/UserIcon.tsx"
  - "apps/web/src/lib/core/util/openInNewSplit.test.ts"
  - "apps/web/src/lib/core/util/openInNewSplit.ts"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(ux): make shift click always open in new split if possible

[#6462](https://github.com/macro-inc/macro/pull/6462), merged 2026-09-16.

## Symptom

Shift-clicking items such as agent resources, canvas mentions, and channel attachments did not consistently open a new split.

## Root cause

Some handlers omitted the click event or called `replaceOrInsertSplit` without passing the modifier as a split preference.

## Fix

The affected callers use `openWithSplit` and pass `event.shiftKey` as `preferNewSplit`. Attachment rows forward the click event, and calendar detail links forward the same preference.

## How it was found

_not recorded_

## Prevention

The diff updates `apps/web/src/features/home/home-recent-sessions.test.tsx` and `apps/web/src/lib/core/util/openInNewSplit.test.ts` for split-opening behavior.

## Prior art

None found.

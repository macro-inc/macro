---
pr: 5471
title: "fix(core/user): replace calls to useDisplayName with getDisplayName to remove stale username bugs"
date: 2026-08-11
area: "core/user"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/app-sidebar/utils.ts"
  - "apps/web/src/components/app/side-panel/FileSidePanelSections.tsx"
  - "apps/web/src/features/block-call/component/sidepanel/CallSidePanelSections.tsx"
  - "apps/web/src/features/block-channel/component/Compose.tsx"
  - "apps/web/src/features/block-email/component/FromInboxSelector.tsx"
  - "apps/web/src/features/block-email/component/compose/Compose.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/block-md/history/HistoryContext.tsx"
  - "apps/web/src/features/block-md/history/HistorySessionList.tsx"
  - "apps/web/src/features/calendar/events/EventDetails.tsx"
  - "apps/web/src/features/channel/Call/CallOverlay.tsx"
  - "apps/web/src/features/channel/Call/ChannelCallTab.tsx"
  - "apps/web/src/features/channel/Call/InCallPanel/InCallParticipantsListPopover.tsx"
  - "apps/web/src/features/channel/Call/InCallPanel/InCallStripAvatarImage.tsx"
  - "apps/web/src/features/channel/Call/tests/call-overlay-muted.test.tsx"
  - "apps/web/src/features/channel/CreateChannelModal.tsx"
  - "apps/web/src/features/channel/Message/FromPill.tsx"
  - "apps/web/src/features/channel/Message/SenderName.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/entity/components/Badges.tsx"
  - "apps/web/src/features/entity/components/DisplayName.tsx"
  - "apps/web/src/features/entity/composed/list-entity/channel.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-inbox-layout.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-description.tsx"
  - "apps/web/src/features/entity/extractors/entity-email-participants.tsx"
  - "apps/web/src/features/entity/extractors/entity-owner.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/task-grid-layout.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/task-group-header.tsx"
  - "apps/web/src/features/notifications/notification-resolvers.ts"
  - "apps/web/src/features/notifications/tests/notification-resolvers.test.ts"
  - "apps/web/src/features/property/extractors/PropertyText.tsx"
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.tsx"
  - "apps/web/src/features/settings/Team.tsx"
  - "apps/web/src/features/team-invitations/TeamInviteAcceptance.tsx"
  - "apps/web/src/lib/core/comments/discussion/Discussion.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ListTeamMembers.tsx"
  - "apps/web/src/lib/core/component/DetailsDrawer.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/UserMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/blame-tooltip/BlameTooltip.tsx"
  - "apps/web/src/lib/core/component/NotificationRenderer.tsx"
  - "apps/web/src/lib/core/component/References.tsx"
  - "apps/web/src/lib/core/component/UserIcon.tsx"
  - "apps/web/src/lib/core/user/displayName.ts"
  - "apps/web/src/lib/core/user/index.ts"
severity: user-facing
source: enriched
---

# fix(core/user): replace calls to useDisplayName with getDisplayName to remove stale username bugs

[#5471](https://github.com/macro-inc/macro/pull/5471), merged 2026-08-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`core/user/displayName.ts` adds `getDisplayName` and `getDisplayNameParts`. Call sites including the sidebar and notification resolvers switch to the getters and read them from their reactive accessors where needed.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Call/tests/call-overlay-muted.test.tsx` and `apps/web/src/features/notifications/tests/notification-resolvers.test.ts` update their display-name dependencies.

## Prior art

None found.

---
pr: 9341
title: "fix(channels): create DMs on the first message, not when opening a person"
date: 2026-11-05
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingParticipants.tsx"
  - "apps/web/src/features/block-channel/component/Compose.tsx"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.test.tsx"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/Input/DraftComposer.tsx"
  - "apps/web/src/features/channel/Participants/ChannelParticipantsTab.tsx"
  - "apps/web/src/features/channel/primitives/pending-direct-messages.ts"
  - "apps/web/src/features/channel/views/pending-direct-message.tsx"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/PendingDirectMessageDetail.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/open-command-result.test.ts"
  - "apps/web/src/features/command/open-command-result.ts"
  - "apps/web/src/features/entity/owner/owner-display.test.tsx"
  - "apps/web/src/lib/core/component/UserCardDrawer.test.tsx"
  - "apps/web/src/lib/core/component/UserIcon.tsx"
  - "apps/web/src/lib/core/component/UserTooltip.test.tsx"
  - "apps/web/src/lib/core/component/firstPartyBotMark.test.tsx"
  - "apps/web/src/lib/core/component/userCardActions.tsx"
  - "apps/web/src/lib/core/util/open-direct-message.ts"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/command-menu.ts"
  - "apps/web/src/lib/i18n/locales/es.ts"
  - "apps/web/src/lib/i18n/locales/fi.ts"
  - "apps/web/src/lib/i18n/locales/fr.ts"
  - "apps/web/src/lib/i18n/locales/hi.ts"
  - "apps/web/src/lib/i18n/locales/id.ts"
  - "apps/web/src/lib/i18n/locales/it.ts"
  - "apps/web/src/lib/i18n/locales/ja.ts"
  - "apps/web/src/lib/i18n/locales/ko.ts"
  - "apps/web/src/lib/i18n/locales/nb.ts"
  - "apps/web/src/lib/i18n/locales/nl.ts"
  - "apps/web/src/lib/i18n/locales/pl.ts"
  - "apps/web/src/lib/i18n/locales/pt-PT.ts"
  - "apps/web/src/lib/i18n/locales/ru.ts"
  - "apps/web/src/lib/i18n/locales/sv.ts"
  - "apps/web/src/lib/i18n/locales/th.ts"
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
  - "apps/web/src/lib/queries/channel/channels.ts"
  - "apps/web/src/lib/queries/channel/get-or-create-dm.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(channels): create DMs on the first message, not when opening a person

[#9341](https://github.com/macro-inc/macro/pull/9341), merged 2026-11-05.

## Symptom

Opening an empty DM from a participant or search result made it appear in both users' lists before anyone sent a message.

## Root cause

The open action called `get_or_create_dm` immediately for people without an existing conversation.

## Fix

Use `useOpenDirectMessage` for open actions and show a local pending conversation for an unmatched recipient. Create the server DM and replace the local target on the first send.

## How it was found

_not recorded_

## Prevention

`NewChannelBlockAdapter.test.tsx`, `UserTooltip.test.tsx`, and `open-command-result.test.ts` cover the pending DM surface and entry points.

## Prior art

None found.

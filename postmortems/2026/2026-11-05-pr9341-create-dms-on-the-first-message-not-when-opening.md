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
source: backfilled
---

# fix(channels): create DMs on the first message, not when opening a person

[#9341](https://github.com/macro-inc/macro/pull/9341), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Clicking a person in a shared channel (their avatar, the user card's DM action, a channel or call participant, or a person in Cmd+K or mobile search) took you to your DM with them by calling `get_or_create_dm`. The DM was created on click and showed up in both people's DM lists even if nobody ever sent a message.

## Fix

Clicking a person still takes you to your DM with them. If one exists, it opens. If not, the DM opens as it looks when empty (their name and avatar, "Say hello", the composer) under a temporary `pending-dm-` id that only the open tab maps to the person. Nothing exists on the server, so neither person's list shows it. The first message creates the DM, posts it, and the view becomes the real conversation.

- Desktop opens it in Chat; touch opens it as a front pane.
- Reloading a pending URL opens the Chat list on desktop and closes the pane on touch.
- The Draft message page's composer moves into a shared `DraftComposer` that both use.
- Starting a call with one person, sharing to a person, and a form's Message owner button still create the DM right away. Empty DMs that already exist stay in lists.

MACRO-4513

Created with Claude Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-channel/component/NewChannelBlockAdapter.test.tsx`
- `apps/web/src/features/channels-view/channels-view.test.tsx`
- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/open-command-result.test.ts`
- `apps/web/src/features/entity/owner/owner-display.test.tsx`
- `apps/web/src/lib/core/component/UserCardDrawer.test.tsx`
- `apps/web/src/lib/core/component/UserTooltip.test.tsx`
- `apps/web/src/lib/core/component/firstPartyBotMark.test.tsx`

## Prior art

_not recorded_

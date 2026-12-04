---
pr: 13205
title: "fix(channels): wait for a channel's participants in the @ menu and say who can be mentioned"
date: 2026-12-03
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/features/channel/use-channel-participants.ts"
  - "apps/web/src/features/channel/use-message-participants.test.ts"
  - "apps/web/src/features/channel/use-message-participants.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/types.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionsMenuItem.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/messages/configured-message-editor.ts"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "apps/web/tests/channels-e2e/composer.spec.ts"
  - "apps/web/tests/channels-e2e/harness/api.ts"
  - "apps/web/tests/channels-e2e/harness/composer.ts"
  - "apps/web/tests/channels-e2e/ledger/inventory.tsv"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): wait for a channel's participants in the @ menu and say who can be mentioned

[#13205](https://github.com/macro-inc/macro/pull/13205), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

In a channel's composer, typing a person's name in the `@` menu sometimes offered their DM conversation instead of the person. Sometimes the person was there and sometimes not.

- **A non-member is never offered, by design.** Since channels were rebuilt (#1677), a channel composer's People is the channel's participants, a closed list. A person who is not a participant is never offered, and nothing says why.
- **The DM row looks like the person.** The menu's Channels section lists conversations, and a one-to-one DM is named after the other person. Typing that person's name matches the DM, which looks like the person but is a link to the conversation.
- **A loading race.** Until the participants load, People is an empty closed list with no loading state. A member typed in that window gets "No results" and appears only later. The participants call is fast on the server (7 ms median, 220 ms p99 over 7 days), so the window is mostly a cold start or a slow network.

The channel directory work (#11579, #11829, #11830, #12357, #12776) does not decide who is offered and is not involved.

## Fix

- `useUsersMention` takes a conversation scope, `ConversationPeople`, beside the existing closed list.
  - While `members` is undefined, People waits with its loading rows, as it does for the people directory.
  - `failed` with `retry` shows the existing "Couldn't load people" row. Its Retry reads the participants again, and so does a Retry after the wait gives up on a read that never answered.
  - A conversation never reads the people directory.
- A typed name that no participant and no group (`@here`) matches shows the note "Only participants can be mentioned here" under People. It also shows at the top of the phone list. The note is a new optional `note` on a menu category.
- `channelMentionPeople` builds the scope from `useChannelParticipants`, which now reports `loaded`, `failed` and `retry`. The channel view and every composer on a channel use it.
- Who can be mentioned is unchanged, and DM rows still show under Channels.
  - Rejected: listing non-members marked as not in the channel. It needs a people search on every name typed in a channel composer, and that search has no bound on the server.
  - Rejected: letting non-members be mentioned. A mention notifies them, including about a private channel they can't read.
  - Open choice: hiding one-to-one DM rows in channel composers. It is easy to add if wanted.
- @ menu rows carry `data-mention-item` (their kind). The channels suite adds CMP-17 (desktop) and CMP-18 (phone), for a name no participant has, and CMP-19, for a member typed while the participants load. A new harness call gets the one direct message with a person, instead of making a new one each run.

Two behaviours of the shared menu now reach channel composers too, unchanged.
- On a phone, the list shows only People while People waits, as it already does in document composers, so rows don't move when people land.
- The Retry row can be pressed but not reached with the keyboard, as is already true for the people directory.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/tests/input-slots.test.tsx`
- `apps/web/src/features/channel/use-message-participants.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts`
- `apps/web/tests/channels-e2e/composer.spec.ts`
- `apps/web/tests/channels-e2e/harness/api.ts`
- `apps/web/tests/channels-e2e/harness/composer.ts`
- `apps/web/tests/channels-e2e/ledger/inventory.tsv`

## Prior art

_not recorded_

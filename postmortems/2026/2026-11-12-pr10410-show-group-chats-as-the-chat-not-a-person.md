---
pr: 10410
title: "fix(notifications-inbox): show group chats as the chat, not a person"
date: 2026-11-12
area: "notifications-inbox"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/group-chat-name.test.ts"
  - "apps/web/src/features/channel/group-chat-name.ts"
  - "apps/web/src/features/entity/composed/list-entity/channel.tsx"
  - "apps/web/src/features/entity/extractors/entity-title.tsx"
  - "apps/web/src/features/home/components/HomeListEntity.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/group-chat-rows.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/group-chat-rows.html"
  - "apps/web/src/features/notifications-inbox/browser-test/group-chat-rows.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/playwright.config.ts"
  - "apps/web/src/features/notifications-inbox/primitives/describe-row.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/describe-row.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-row-avatar.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
severity: user-facing
source: backfilled
---

# fix(notifications-inbox): show group chats as the chat, not a person

[#10410](https://github.com/macro-inc/macro/pull/10410), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

In the notifications inbox, a group chat's message row looked like a message from one person: it showed the avatar of whoever wrote last, was titled by a list of senders ("Ana, Leo and 7 others"), and an unnamed group chat spelled out every participant, including the reader. Other lists repeated the full participant list too.

MACRO-01a1cb96-0336-7966-a2bf-fd42b050baed

Before/after on phone and desktop: https://claude.ai/artifact/Xc9KxuMhHjpBoJ3TwvDBo5

## Fix

- Group chat message rows (private channel, `channel_message_send`) show the chat: its picture through the shared channel avatar, or the channel kind circle, instead of the last sender's avatar (`notifications-inbox/views/inbox-row-avatar.tsx`).
- Those rows are titled by the chat's name and put the sender in the body (`Ana: Message 9`). The name comes from the row's channel entity, which is named for the reader, rather than the notification's copy, which is named for the sender and lists the reader.
- `features/channel/group-chat-name.ts`: an unnamed group chat with more than three people shortens to two names and a count. The client cannot tell a chosen name from a server-built one, so the shortening applies to any private-channel name with more than three comma-separated parts.
- Search rows, entity titles, Soup inbox cards, Home thread rows and the composer placeholder use the shortened name; a group chat named for its people no longer gets a `#` prefix. Named private channels keep theirs.
- A backend-free desktop/phone Playwright fixture renders the real inbox row over synthetic notifications (`notifications-inbox/browser-test`); it fails on the base commit and passes here.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/group-chat-name.test.ts`
- `apps/web/src/features/notifications-inbox/browser-test/group-chat-rows.browser.e2e.ts`
- `apps/web/src/features/notifications-inbox/browser-test/group-chat-rows.html`
- `apps/web/src/features/notifications-inbox/browser-test/group-chat-rows.tsx`
- `apps/web/src/features/notifications-inbox/browser-test/playwright.config.ts`
- `apps/web/src/features/notifications-inbox/primitives/describe-row.test.ts`

## Prior art

_not recorded_

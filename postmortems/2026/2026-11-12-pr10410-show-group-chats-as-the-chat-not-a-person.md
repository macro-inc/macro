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
source: enriched
---

# fix(notifications-inbox): show group chats as the chat, not a person

[#10410](https://github.com/macro-inc/macro/pull/10410), merged 2026-11-12.

## Symptom

A group chat message in the notifications inbox looked like a message from one person, and unnamed group titles could list every participant.

## Root cause

The row presented the last sender's avatar and used a sender-based title, while other lists displayed the raw participant-based channel name.

## Fix

The inbox row presents the group avatar and group name, with the sender in the message body. `group-chat-name.ts` abbreviates unnamed groups for compact lists.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/group-chat-name.test.ts` checks name formatting and the notifications inbox's `browser-test/group-chat-rows.browser.e2e.ts` checks row presentation.

## Prior art

None found.

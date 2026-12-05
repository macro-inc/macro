---
pr: 2765
title: "fix(ai): paywall free users"
date: 2026-04-22
area: "ai"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/core/util/create.ts"
severity: user-facing
source: enriched
---

# fix(ai): paywall free users

[#2765](https://github.com/macro-inc/macro/pull/2765), merged 2026-04-22.

## Symptom

Sending an AI message from the entity-list composer could have no visible effect for a free user.

## Root cause

`SoupChatInputInner` did not gate sends on paid access, and `createChat` did not check the cached license status before calling the service.

## Fix

`SoupChatInput.tsx` opens the chat-limit paywall for users without paid access. `create.ts` also checks for an active or trialing license before creating a chat outside native mobile.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 2352
title: "fix(ai): Fix unowned `createEffect` + fix remounting messages"
date: 2026-04-03
area: "ai"
crates: []
paths:
  - "js/app/packages/app/types.d.ts"
  - "js/app/packages/block-chat/component/Chat.tsx"
  - "js/app/packages/core/component/AI/component/message/AssistantMessage.tsx"
  - "js/app/packages/core/component/AI/state/createChatController.ts"
severity: user-facing
source: enriched
---

# fix(ai): Fix unowned `createEffect` + fix remounting messages

[#2352](https://github.com/macro-inc/macro/pull/2352), merged 2026-04-03.

## Symptom

Assistant message parts remounted during updates. Chat also set up a reactive stream effect without an owner.

## Root cause

`attachStream` in `createChatController.ts` created effects without carrying the chat component's Solid owner into the attachment call. `AssistantMessage.tsx` rebuilt message parts without stable keys.

## Fix

`Chat.tsx` captures its owner and passes it to `attachStream`, which runs stream setup with that owner. `AssistantMessageParts` uses stable keys, including tool-call IDs, to keep rendered parts mounted as content changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

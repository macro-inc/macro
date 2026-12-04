---
pr: 63
title: "fix(command+k): update go to search snippet location"
date: 2025-11-11
area: "command+k"
crates: []
paths:
  - "js/app/packages/app/component/command/KonsoleItem.tsx"
  - "js/app/packages/block-chat/blockClient.ts"
  - "js/app/packages/block-chat/component/Chat.tsx"
  - "js/app/packages/block-chat/signal/pendingLocationParams.ts"
  - "js/app/packages/block-pdf/component/Block.tsx"
  - "js/app/packages/block-pdf/signal/location.ts"
  - "js/app/packages/core/component/AI/component/message/ChatMessages.tsx"
severity: user-facing
source: enriched
---

# fix(command+k): update go to search snippet location

[#63](https://github.com/macro-inc/macro/pull/63), merged 2025-11-11.

## Symptom

Command+K search snippets needed to jump to the match inside the target block, including a specific message in an AI chat.

## Root cause

`buildSnippetUrl` in `KonsoleItem.tsx` encoded the snippet location in URL query parameters. The chat block client had no `goToLocationFromParams` method to pass a message ID to the rendered messages.

## Fix

`KonsoleItem.tsx` resolves the target block through the orchestrator and sends snippet location parameters to its handle. `Chat.tsx` registers the location method and stores its parameters in `pendingLocationParamsSignal`. `ChatMessages.tsx` uses the message ID to center the matching element in the chat and highlight it briefly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

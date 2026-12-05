---
pr: 3778
title: "fix(ai): make tool rendering stable during streaming"
date: 2026-06-04
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/message/AssistantMessage.tsx"
  - "js/app/packages/core/component/AI/component/message/AssistantMessageParts.test.tsx"
  - "js/app/packages/core/component/AI/component/message/AssistantMessageParts.tsx"
severity: user-facing
source: enriched
---

# fix(ai): make tool rendering stable during streaming

[#3778](https://github.com/macro-inc/macro/pull/3778), merged 2026-06-04.

## Symptom

Tool rendering was unstable as assistant responses streamed in.

## Root cause

`AssistantMessage.tsx` handled the changing assistant parts and their tool output in the message component, so updates could recreate part renderers.

## Fix

`AssistantMessage.tsx` delegates parts rendering to `AssistantMessageParts.tsx`. The renderer tracks tool calls and their responses by ID and separates response records from the visible parts list.

## How it was found

_not recorded_

## Prevention

`js/app/packages/core/component/AI/component/message/AssistantMessageParts.test.tsx` adds rendering lifecycle checks for streamed parts.

## Prior art

- [#2352](https://github.com/macro-inc/macro/pull/2352): Earlier fix for assistant message remounting.

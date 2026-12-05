---
pr: 4251
title: "fix(chat): persist selected model across new-chat redirect (macro-1940)"
date: 2026-06-22
area: "chat"
crates: []
paths:
  - "js/app/packages/block-chat/component/Chat.tsx"
  - "js/app/packages/core/component/AI/signal/pendingSend.ts"
severity: user-facing
source: enriched
---

# fix(chat): persist selected model across new-chat redirect (macro-1940)

[#4251](https://github.com/macro-inc/macro/pull/4251), merged 2026-06-22.

## Symptom

The model picker reset to the default when the unified list redirected into a new chat.

## Root cause

`Chat.tsx` initialized its selector from stored chat or local draft state without reading the model carried in the pending send.

## Fix

`pendingSend.ts` adds `peekPendingSend`, which reads without consuming the pending request. `Chat` uses its model first when initializing the selector.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

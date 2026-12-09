---
pr: 4250
title: "fix(chat): persist model selector draft across reloads (macro-1966)"
date: 2026-06-22
area: "chat"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/block-chat/component/Chat.tsx"
  - "js/app/packages/core/component/AI/util/storage.ts"
severity: user-facing
source: enriched
---

# fix(chat): persist model selector draft across reloads (macro-1966)

[#4250](https://github.com/macro-inc/macro/pull/4250), merged 2026-06-22.

## Symptom

The draft chat model choice could be lost on reload or navigation in existing chat and the Soup composer.

## Root cause

The composer entry points did not restore the selection through the same persisted draft state as other inputs.

## Fix

In `Chat.tsx`, chat initialization restores the saved draft model with the chat's model as a fallback. `SoupChatInput.tsx` seeds its provider with the persisted Soup selection from `AI/util/storage.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

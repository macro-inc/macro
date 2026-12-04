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
source: backfilled
---

# fix(chat): persist model selector draft across reloads (macro-1966)

[#4250](https://github.com/macro-inc/macro/pull/4250), merged 2026-06-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Persists the chat model selector's draft state across reloads and navigation for both the existing-chat composer and the new-chat soup composer, mirroring how draft text and attachments are already restored (macro-1966).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

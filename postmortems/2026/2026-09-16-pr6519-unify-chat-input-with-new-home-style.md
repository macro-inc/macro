---
pr: 6519
title: "fix: unify chat input with new home style"
date: 2026-09-16
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/block-chat/component/Chat.tsx"
  - "apps/web/src/features/home/home-chat-input.tsx"
severity: user-facing
source: enriched
---

# fix: unify chat input with new home style

[#6519](https://github.com/macro-inc/macro/pull/6519), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

The Agents workspace used a separate composer and new-session handler, while the chat
block used separate input layout styling.

## Fix

`apps/web/src/features/agents-view/views/AgentsView.tsx` uses `HomeChatInput` and
supplies an open callback to keep the resulting conversation in the workspace.
`apps/web/src/features/home/home-chat-input.tsx` adds that callback option, and the chat
block adjusts its composer layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

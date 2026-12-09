---
pr: 9271
title: "fix(whatsapp-linked): import history from the chat, without a phone prompt"
date: 2026-11-02
area: "whatsapp-linked"
crates:
  - "web"
paths:
  - "apps/web/src/features/external-chat/context/external-chat-context.tsx"
  - "apps/web/src/features/external-chat/core/chat.ts"
  - "apps/web/src/features/external-chat/queries/capabilities.ts"
  - "apps/web/src/features/external-chat/queries/production-api.ts"
  - "apps/web/src/features/external-chat/tests/fake-capabilities.ts"
  - "apps/web/src/features/external-chat/views/external-chat-view.test.tsx"
  - "apps/web/src/features/external-chat/views/external-chat-view.tsx"
  - "apps/web/src/features/whatsapp-linked/AGENTS.md"
  - "apps/web/src/features/whatsapp-linked/components/history-import-prompt.tsx"
  - "apps/web/src/lib/queries/external-chats/index.ts"
  - "apps/web/tests/functional/whatsapp-linked.spec.ts"
  - "docs/agent-guide/external.md"
  - "docs/architecture/whatsapp-linked-devices.md"
severity: user-facing
source: enriched
---

# fix(whatsapp-linked): import history from the chat, without a phone prompt

[#9271](https://github.com/macro-inc/macro/pull/9271), merged 2026-11-02.

## Symptom

The WhatsApp import prompt returned on every launch and could cover the composer on phones.

## Root cause

The prompt only remembered dismissal for the current session, and the flow offered import through that app-wide prompt.

## Fix

The owner can start history import from a bar in the external chat view. `history-import-prompt.tsx` skips mobile and persists dismissal for the same waiting chat set.

## How it was found

_not recorded_

## Prevention

`external-chat/views/external-chat-view.test.tsx` covers the in-chat import action.

## Prior art

- [#9250](https://github.com/macro-inc/macro/pull/9250): Made history import require an explicit owner action.

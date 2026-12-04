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
source: backfilled
---

# fix(whatsapp-linked): import history from the chat, without a phone prompt

[#9271](https://github.com/macro-inc/macro/pull/9271), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

After #9250, the bottom-right **Import WhatsApp history** prompt came back every time the app opened. On phones it also sat over the composer, just above the keyboard. Its close was only kept for the session because the prompt was the one way to start an import, so dismissing it for good would have stranded those chats.

## Fix

- **Import from the chat itself.** A chat waiting for its owner's phone shows a slim bar under the header: "Open WhatsApp on your phone to import earlier messages." with **Import**. It's visible however far back the timeline is scrolled; the earlier spot above the oldest message only appeared once every older page was loaded. It goes through a new `importHistory` capability of the external-chat view, which posts `/whatsapp/history-import`. Shared viewers still see "Earlier messages wait for the owner's phone" and no button.
- **No prompt on phones.** `WhatsAppHistoryImportPrompt` skips `isMobile()`, where the prompt region covers the composer.
- **A close sticks again** (`persistKey`), until a different set of chats needs importing. The chat bar keeps the import reachable, which was the concern behind making it session-only.
- For the owner, the header subtitle and the note above the oldest message no longer repeat what the bar says.
- **Tests:** a view test covers the bar's button and its absence for viewers. The functional test checks there's no prompt on phones and that the chat's **Import** posts the import. The agent guide, architecture doc and feature AGENTS.md are updated.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/external-chat/tests/fake-capabilities.ts`
- `apps/web/src/features/external-chat/views/external-chat-view.test.tsx`
- `apps/web/tests/functional/whatsapp-linked.spec.ts`

## Prior art

_not recorded_

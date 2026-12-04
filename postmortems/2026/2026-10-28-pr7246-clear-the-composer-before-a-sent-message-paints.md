---
pr: 7246
title: "fix(web): clear the composer before a sent message paints"
date: 2026-10-28
area: "web"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/block-chat/component/Chat.tsx"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/browser-test/send.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/create-input-commands.ts"
  - "apps/web/src/features/channel/Input/create-input-state.ts"
  - "apps/web/src/features/channel/Input/tests/create-input-commands.test.ts"
  - "apps/web/src/lib/core/component/AI/util/storage.test.ts"
  - "apps/web/src/lib/core/component/AI/util/storage.ts"
  - "apps/web/src/lib/core/messages/create-message-composer.test.ts"
  - "apps/web/src/lib/core/messages/create-message-composer.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(web): clear the composer before a sent message paints

[#7246](https://github.com/macro-inc/macro/pull/7246), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Sent messages could remain in the composer or reappear after a remount.

## Fix

- Clear channel and shared message drafts before delivery and restore failed sends when no newer content has been entered.
- Track only host draft changes when updating the agent editor, preserving initial drafts and clearing host state before editor state.
- Persist empty AI chat drafts immediately and cancel pending draft saves.
- Cover draft recovery and desktop and phone send behavior with regression checks.
- Trace composer dispatch and channel mutation outcomes with opaque message IDs.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/ChatComposer.test.tsx`
- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/draft.tsx`
- `apps/web/src/features/channel/Input/browser-test/send.browser.e2e.ts`
- `apps/web/src/features/channel/Input/tests/create-input-commands.test.ts`
- `apps/web/src/lib/core/component/AI/util/storage.test.ts`
- `apps/web/src/lib/core/messages/create-message-composer.test.ts`

## Prior art

_not recorded_

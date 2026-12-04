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
source: enriched
---

# fix(web): clear the composer before a sent message paints

[#7246](https://github.com/macro-inc/macro/pull/7246), merged 2026-10-28.

## Symptom

A sent message could remain in the composer or reappear after remounting it.

## Root cause

Draft state was cleared too late for pending delivery, and pending draft saves or host state could restore the old value.

## Fix

Clear channel and shared drafts before delivery and restore them on failure only if there is no newer draft. In the agent and AI chat composers, apply only host draft changes and persist empty drafts immediately while canceling outstanding saves.

## How it was found

_not recorded_

## Prevention

The diff adds composer recovery and desktop and phone send coverage in the channel browser and input tests.

## Prior art

None found.

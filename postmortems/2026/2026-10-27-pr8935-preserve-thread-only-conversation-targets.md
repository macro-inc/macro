---
pr: 8935
title: "fix(channels): preserve thread-only conversation targets"
date: 2026-10-27
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channels-view/channels-route.ts"
  - "apps/web/src/features/home/home-route-schema.test.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/images/conversation-thread-target.png"
severity: user-facing
source: enriched
---

# fix(channels): preserve thread-only conversation targets

[#8935](https://github.com/macro-inc/macro/pull/8935), merged 2026-10-27.

## Symptom

Conversation URLs with a thread ID but no message ID opened the latest channel messages instead of the thread.

## Root cause

The shared channel URL schema did not derive a message target from a standalone thread ID.

## Fix

Normalize an absent or empty message ID to the thread root in `channels-route.ts`. Retain explicit reply targets and use the normalized target across Home, Chat, and touch routes.

## How it was found

_not recorded_

## Prevention

Added thread-only navigation cases in `home/home-route-schema.test.ts`.

## Prior art

None found.

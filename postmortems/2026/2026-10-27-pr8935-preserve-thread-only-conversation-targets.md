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
source: backfilled
---

# fix(channels): preserve thread-only conversation targets

[#8935](https://github.com/macro-inc/macro/pull/8935), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Conversation URLs containing a thread ID without a message ID opened the latest messages instead of the requested thread root. Home, Chat, and touch conversations shared the same decoding gap.

## Fix

- Normalize missing or empty message IDs to the thread root in the shared channel URL schema.
- Preserve explicit reply targets and canonicalize thread-only URLs for reloads.
- Add regressions covering Home inline targets and touch redirects, and update the navigation guides.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/home-route-schema.test.ts`

## Prior art

_not recorded_

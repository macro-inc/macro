---
pr: 9590
title: "fix(comments): fold an outside press and compact Open session"
date: 2026-11-04
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/AgentSessionLink.tsx"
  - "apps/web/src/features/channel/Message/Content.tsx"
  - "apps/web/src/features/channel/Message/tests/collapsible-content.test.tsx"
  - "apps/web/src/lib/core/comments/MinimizedThreads.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(comments): fold an outside press and compact Open session

[#9590](https://github.com/macro-inc/macro/pull/9590), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

A long comment in a floating card stayed fully open after a press outside the card. The same press closes an expanded minimized card, and the message stayed expanded with it.

The labeled Open session chip also takes a line of its own in that narrow card.

## Fix

The expanded body listens for a press outside its comment card and folds back to the preview, resetting its scroll. Presses on the card, that card's margin badge, and menus or dialogs portaled outside the app leave the body expanded.

In a comment card, Open session is the icon-only button a narrow agent card uses. Channels keep the labeled chip.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/tests/collapsible-content.test.tsx`

## Prior art

_not recorded_

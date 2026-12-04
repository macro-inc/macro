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
source: enriched
---

# fix(comments): fold an outside press and compact Open session

[#9590](https://github.com/macro-inc/macro/pull/9590), merged 2026-11-04.

## Symptom

Pressing outside a floating comment card could leave its long message expanded, and Open session could take its own line in the narrow card.

## Root cause

The body did not respond to outside presses, and `AgentSessionLink` used the same labeled chip in both comment cards and channels.

## Fix

Collapse and reset expanded content on outside press while ignoring the card's own badge and relevant portaled controls. Use an icon-only Open session button in compact comment cards.

## How it was found

_not recorded_

## Prevention

Update outside-press and compact-link coverage in `features/channel/Message/tests/collapsible-content.test.tsx`.

## Prior art

- [#6825](https://github.com/macro-inc/macro/pull/6825): Earlier work on dismissal of floating margin threads.

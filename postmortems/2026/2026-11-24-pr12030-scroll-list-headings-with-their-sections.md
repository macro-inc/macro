---
pr: 12030
title: "fix(agents): scroll list headings with their sections"
date: 2026-11-24
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/components/phone-list-heading.tsx"
  - "apps/web/src/features/agents-view/components/phone-list-section.tsx"
  - "apps/web/src/features/agents-view/phone-list.test.tsx"
  - "apps/web/src/features/agents-view/phone-list.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.test.tsx"
  - "apps/web/src/features/agents-view/views/archived-conversations/archived-conversations.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): scroll list headings with their sections

[#12030](https://github.com/macro-inc/macro/pull/12030), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Sticky collection headings obscured neighboring list content. Grouping headings with their rows improves ownership, but the headings do not need to remain pinned while the list scrolls.

## Fix

Waiting, Favorites, Conversations, and Archived remain section containers with normal in-flow headings. One measured floating-island height supplies the list scroller's top padding. Headings scroll with their section and have no separate positioning offset.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/phone-list.test.tsx`
- `apps/web/src/features/agents-view/views/AgentsView.test.tsx`

## Prior art

_not recorded_

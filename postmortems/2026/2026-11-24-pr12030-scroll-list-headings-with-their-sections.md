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
source: enriched
---

# fix(agents): scroll list headings with their sections

[#12030](https://github.com/macro-inc/macro/pull/12030), merged 2026-11-24.

## Symptom

Sticky collection headings obscured nearby rows while scrolling the Agents phone list.

## Root cause

Each section heading used its own sticky positioning and offset.

## Fix

Group headings and rows in `phone-list-section.tsx` and keep them in normal flow. Use one measured floating-island height for the list's top padding.

## How it was found

_not recorded_

## Prevention

Updated `phone-list.test.tsx` and `views/AgentsView.test.tsx`.

## Prior art

None found.

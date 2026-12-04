---
pr: 10028
title: "fix(agents): focus the composer after New \u2192 Conversation"
date: 2026-11-06
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentCreateMenu.test.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): focus the composer after New → Conversation

[#10028](https://github.com/macro-inc/macro/pull/10028), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

Choosing Conversation from the Agents sidebar's New menu left focus on the New button, so typing went nowhere. The menu ran its action in a microtask, before Kobalte closed the menu and returned focus to its trigger, which took focus back from the composer.

MACRO-4968

## Fix

- The New menu records the chosen action and runs it from `onCloseAutoFocus`, skipping the return to the trigger, as the Tasks New menu already does. This covers every New choice (Conversation, Work agent, Coding agent, Routine).
- A test opens the menu, picks each choice, and checks that focus stays where the action put it. The sidebar test turns off menu motion so the menu can close in jsdom.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/AgentCreateMenu.test.tsx`
- `apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx`

## Prior art

_not recorded_

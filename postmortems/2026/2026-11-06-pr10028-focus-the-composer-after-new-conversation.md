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
source: enriched
---

# fix(agents): focus the composer after New → Conversation

[#10028](https://github.com/macro-inc/macro/pull/10028), merged 2026-11-06.

## Symptom

Choosing Conversation from the Agents sidebar New menu left keyboard focus on the menu
trigger instead of the composer.

## Root cause

The action ran in a microtask before Kobalte restored focus to the trigger during close.

## Fix

`apps/web/src/features/agents-view/components/AgentsSidebar.tsx` records the chosen
action and runs it from `onCloseAutoFocus`. It prevents focus restoration to the trigger
when an action handles focus.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/components/AgentCreateMenu.test.tsx` checks focus
after each New choice. The sidebar test disables menu motion so the close can complete
in the fixture.

## Prior art

None found.

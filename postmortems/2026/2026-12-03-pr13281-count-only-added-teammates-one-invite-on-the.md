---
pr: 13281
title: "fix(agents): count only added teammates, one invite on the phone list, no internal schedules in the status line"
date: 2026-12-03
area: "agents"
crates:
  - "teammate"
  - "web"
paths:
  - "apps/web/src/features/agents-view/browser-test/teammate-agents/teammate-agents.browser.e2e.ts"
  - "apps/web/src/features/agents-view/phone-list.test.tsx"
  - "apps/web/src/features/agents-view/phone-list.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/agents-sidebar/teammate-agents-section.tsx"
  - "docs/agent-guide/ai-chat.md"
  - "packages/teammate/behavior/index.ts"
severity: user-facing
source: backfilled
---

# fix(agents): count only added teammates, one invite on the phone list, no internal schedules in the status line

[#13281](https://github.com/macro-inc/macro/pull/13281), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

- The Agents section's count included an agent still being invited (the draft row), which isn't one of the team's agents yet.
- The phone Agents list had two create controls for what reads as the same thing: the **New agent** bubble and the teammates section's **+**.
- An idle agent's status line read "Next: self reverts, at 08:18", naming its own revert check, which means nothing to the people watching.

## Fix

- The count leaves out agents not added yet. An added one counts while its row waits for its DM to be listed.
- Where the viewer invites agent teammates (`useInvitesTeammates`: the flag plus invite permission), the phone list drops its New agent bubble, and the bubble row when no custom agents are left in it. The teammates section's **+** is the one invite. Custom agents are still created from the drawer's Agents **+**.
- Every standing schedule (the heartbeat, the revert check, the weekly reflection) counts as the agent's own, so the idle line skips it.

Docs: `docs/agent-guide/ai-chat.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/browser-test/teammate-agents/teammate-agents.browser.e2e.ts`
- `apps/web/src/features/agents-view/phone-list.test.tsx`
- `apps/web/src/features/agents-view/views/AgentsView.test.tsx`

## Prior art

_not recorded_

---
pr: 13275
title: "fix(agents): settle the Agents section when the viewer has no team"
date: 2026-12-03
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/core/teammate-agents.test.ts"
  - "apps/web/src/features/agents-view/core/teammate-agents.ts"
  - "apps/web/src/features/agents-view/views/agents-sidebar/teammate-agents-section.tsx"
severity: user-facing
source: enriched
---

# fix(agents): settle the Agents section when the viewer has no team

[#13275](https://github.com/macro-inc/macro/pull/13275), merged 2026-12-03.

## Symptom

The Agents sidebar could show loading skeletons indefinitely for someone with no team or when their team lookup failed.

## Root cause

The disabled agents query remained pending, and the section used that status before deciding whether a team existed.

## Fix

Derive the section state with `teammateListState` in `teammate-agents.ts`. Hide it when there is no team, show the failure state when lookup fails without a team and wait for agents once a team is known.

## How it was found

Native exploration observed persistent skeletons, and tests showed the section stayed in loading for both the no-team and failed-read cases.

## Prevention

Add cases in `apps/web/src/features/agents-view/core/teammate-agents.test.ts`.

## Prior art

None found.

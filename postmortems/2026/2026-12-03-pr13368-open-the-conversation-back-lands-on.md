---
pr: 13368
title: "fix(agents): open the conversation Back lands on"
date: 2026-12-03
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/primitives/routed-conversation.test.ts"
  - "apps/web/src/features/agents-view/primitives/routed-conversation.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): open the conversation Back lands on

[#13368](https://github.com/macro-inc/macro/pull/13368), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Browser Back to an agent conversation (`/app/agents/<id>`) showed the empty Agents page instead of the conversation.

## Fix

On Back the Agents workspace mounts while its split still reports the page being left, and the effect that follows the route skipped its first run, so it never selected the conversation. The effect now lives in `primitives/routed-conversation.ts` and runs from its first pass.

## How it was found

_not recorded_

## Prevention

Added `routed-conversation.test.ts`, which fails with the old `defer: true` and passes now. In the browser, Back and Forward between Home, `/app/agents` and `/app/agents/<id>` each show the right page after the fix.

## Prior art

_not recorded_

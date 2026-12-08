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
source: enriched
---

# fix(agents): open the conversation Back lands on

[#13368](https://github.com/macro-inc/macro/pull/13368), merged 2026-12-03.

## Symptom

Browser Back could restore the URL for an agent conversation while showing the empty Agents workspace.

## Root cause

Agents could mount while the split still reported the page being left, and the route-following effect deferred its first pass even after the conversation route arrived.

## Fix

`routed-conversation.ts` follows the route on its first effect pass. It selects the conversation when the split entry names it.

## How it was found

A browser run reproduced the mismatch, and workspace logging showed the route changing before the deferred effect ran.

## Prevention

`apps/web/src/features/agents-view/primitives/routed-conversation.test.ts` covers the first route-following pass.

## Prior art

None found.

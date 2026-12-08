---
pr: 8896
title: "fix(agents): stop the Agents workspace remounting on conversation select"
date: 2026-10-27
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/route-views.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/lib/split-router/README.md"
  - "apps/web/src/lib/split-router/routes/define.ts"
  - "apps/web/src/lib/split-router/routes/queries.ts"
  - "apps/web/src/lib/split-router/routes/types.ts"
  - "apps/web/src/lib/split-router/solid/outlet.tsx"
  - "apps/web/src/lib/split-router/tests/solid.test.tsx"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): stop the Agents workspace remounting on conversation select

[#8896](https://github.com/macro-inc/macro/pull/8896), merged 2026-10-27.

## Symptom

Selecting another Agents conversation flashed both the sidebar and the session pane.

## Root cause

The split-router outlet combined different route IDs with per-conversation `remountKey` values, remounting the workspace on each selection.

## Fix

Give the Agents routes a common mount identity and pass the current route reactively to `AgentsView.tsx`. Use a transition so the visible session can stay mounted while loading the next one.

## How it was found

Chromium inspection showed the workspace and all sidebar rows replaced on each click.

## Prevention

The split-router `solid.test.tsx` covers route-driven view reuse.

## Prior art

None found.

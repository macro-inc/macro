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
source: backfilled
---

# fix(agents): stop the Agents workspace remounting on conversation select

[#8896](https://github.com/macro-inc/macro/pull/8896), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Selecting a conversation in the Agents sidebar flashed both the agent list and the session. The whole Agents workspace was remounting on every click: each conversation route had a per-id `remountKey`, and the list, chat, and code routes had different route ids, so the split-router outlet treated every selection as a new view. Tagging DOM nodes in Chromium (against dev) showed `[data-agents-workspace]` and every sidebar row replaced on each click. After that, the fresh session pane hit its own Suspense boundary and showed a centered spinner for ~90–120 ms, even for a cached session.

## Fix

```
before: /agents/A ──click──▶ /agents/B   outlet key ["agents",A] → ["agents",B]  ⇒ remount workspace
after:  /agents/A ──click──▶ /agents/B   outlet key ["agents-workspace",null]   ⇒ same view, route prop updates
                                          └▶ AgentsView: startTransition(select B)
                                             old pane stays until B resolves; sidebar highlights B immediately
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/split-router/tests/solid.test.tsx`

## Prior art

_not recorded_

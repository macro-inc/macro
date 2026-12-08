---
pr: 12562
title: "fix(agents): preserve conversations when switching workspace tabs"
date: 2026-11-30
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/phone-list.tsx"
  - "apps/web/src/features/agents-view/route-views.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): preserve conversations when switching workspace tabs

[#12562](https://github.com/macro-inc/macro/pull/12562), merged 2026-11-30.

## Symptom

Switching Agents destinations could reset the conversation list, lose phone scroll positions, or restore the wrong session.

## Root cause

Workspace destinations recreated the list source and could leave a conversation URL behind a management page.

## Fix

Keep Routines within the shared Agents mount and navigate destinations in the current pane. Restore page and creation intent from the committed entry and preserve independent phone list offsets.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/route-views.test.tsx` and `views/AgentsView.test.tsx` cover workspace navigation and scroll restoration.

## Prior art

- [#8896](https://github.com/macro-inc/macro/pull/8896): It kept Agents mounted during a different conversation navigation transition.

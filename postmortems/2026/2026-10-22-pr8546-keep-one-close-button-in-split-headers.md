---
pr: 8546
title: "fix(agents): keep one close button in split headers"
date: 2026-10-22
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/components/Topbar.test.tsx"
  - "apps/web/src/features/agents-view/components/Topbar.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): keep one close button in split headers

[#8546](https://github.com/macro-inc/macro/pull/8546), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Narrow Agents panes showed two close buttons: the shared `ViewShell.TopBar` controls and an extra button added by the Agents header. The same duplication affected existing chat previews.

## Fix

- Remove the redundant close buttons from the Agents top bar and preview header contribution.
- Keep `ViewShell.TopBar` in previews so sidebar controls, the header context menu, and shared layout remain intact.
- Preserve mobile back navigation and document shared header ownership.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/Topbar.test.tsx`

## Prior art

_not recorded_

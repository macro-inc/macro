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
source: enriched
---

# fix(agents): keep one close button in split headers

[#8546](https://github.com/macro-inc/macro/pull/8546), merged 2026-10-22.

## Symptom

Narrow Agents panes and existing chat previews showed two close buttons.

## Root cause

`Topbar.tsx` and the chat preview's leading header slot supplied their own split close buttons in addition to `ViewShell.TopBar`.

## Fix

`Topbar.tsx` and `AgentsView.tsx` drop their duplicate split controls. The shared top bar still supplies the desktop close button, and the Agents top bar retains mobile back navigation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/components/Topbar.test.tsx` covers header controls.

## Prior art

None found.

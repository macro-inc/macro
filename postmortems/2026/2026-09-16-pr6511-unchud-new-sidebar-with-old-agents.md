---
pr: 6511
title: "fix(agents): unchud new sidebar with old agents"
date: 2026-09-16
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/settings/Agent.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/features/settings/ConnectedAccounts.tsx"
  - "apps/web/src/features/settings/Integrations.tsx"
  - "apps/web/src/features/settings/McpConnections.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ConnectApp.tsx"
  - "apps/web/src/lib/core/constant/settingsTabsConfig.tsx"
severity: user-facing
source: "written"
---

# fix(agents): unchud new sidebar with old agents

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#6511](https://github.com/macro-inc/macro/pull/6511), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`AgentsSidebar.tsx` hides navigation entries for features that are not yet available. `AgentsView.tsx` uses `McpConnections` for its integrations surface, and the settings copy points users to Integrations.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

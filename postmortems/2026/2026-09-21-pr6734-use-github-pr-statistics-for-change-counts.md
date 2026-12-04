---
pr: 6734
title: "fix(agents): use GitHub PR statistics for change counts"
date: 2026-09-21
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-changes/agent-changes.tsx"
  - "apps/web/src/features/agent-changes/components/ChangesToggleButton.tsx"
  - "apps/web/src/features/agent-changes/components/DiffCounts.tsx"
  - "apps/web/src/features/agent-changes/context/agent-changes-context.ts"
  - "apps/web/src/features/agent-changes/primitives/create-agent-changes.ts"
  - "apps/web/src/features/agent-changes/queries/keys.ts"
  - "apps/web/src/features/agent-changes/queries/pull-request-stats.test.ts"
  - "apps/web/src/features/agent-changes/queries/pull-request-stats.ts"
  - "apps/web/src/features/agent-changes/views/SessionChangesControls.tsx"
  - "apps/web/src/features/agent-changes/views/changes-pane.test.tsx"
  - "apps/web/src/features/block-agent/component/sidepanel/AgentSidePanelSections.tsx"
  - "apps/web/src/features/block-agent/state/session-summary.test.ts"
  - "apps/web/src/features/block-agent/state/session-summary.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): use GitHub PR statistics for change counts

[#6734](https://github.com/macro-inc/macro/pull/6734), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Add a pull request statistics query for coding sessions with an associated PR in `agent-changes/queries/pull-request-stats.ts`. Use the reported additions and deletions for the change counts in the agent changes UI.

## How it was found

_not recorded_

## Prevention

Added changes pane coverage in `agent-changes/views/changes-pane.test.tsx`.

## Prior art

None found.

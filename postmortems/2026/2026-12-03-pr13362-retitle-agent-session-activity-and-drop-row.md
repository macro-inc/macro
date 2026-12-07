---
pr: 13362
title: "fix(agents): retitle agent session activity and drop row counts and live dot"
date: 2026-12-03
area: "agents"
crates:
  - "teammate"
  - "web"
paths:
  - "apps/web/src/features/agent-session-activity/browser-test/activity.browser.e2e.ts"
  - "apps/web/src/features/agent-session-activity/components/activity-row.tsx"
  - "apps/web/src/features/agent-session-activity/primitives/create-panel-state.test.ts"
  - "apps/web/src/features/agent-session-activity/primitives/create-panel-state.ts"
  - "apps/web/src/features/agent-session-activity/views/agent-activity-section.test.tsx"
  - "apps/web/src/features/agent-session-activity/views/agent-activity-section.tsx"
  - "apps/web/src/features/block-agent/component/sidepanel/AgentSidePanelSections.tsx"
  - "apps/web/src/lib/i18n/locales/en/agent-work.ts"
  - "docs/agent-guide/ai-chat.md"
  - "packages/teammate/behavior/capabilities/about/context.ts"
  - "packages/teammate/behavior/index.ts"
severity: user-facing
source: enriched
---

# fix(agents): retitle agent session activity and drop row counts and live dot

[#13362](https://github.com/macro-inc/macro/pull/13362), merged 2026-12-03.

## Symptom

The agent activity side panel showed a step count, expand affordance, and Live indicator; the teammate package also referenced a removed schedule-name list.

## Root cause

The activity row and section retained their expandable timeline state, and the teammate about context passed the stale list.

## Fix

`agent-activity-section.tsx` uses the Agent Activity title and removes the Live indicator. `activity-row.tsx` drops the expandable timeline, and teammate schedule filtering uses the `internal` marker.

## How it was found

The activity panel was inspected in a shipped screenshot and the feature browser harness.

## Prevention

`agent-activity-section.test.tsx` updates the title and row expansion expectations.

## Prior art

- [#13281](https://github.com/macro-inc/macro/pull/13281): Filtered internal schedules from agent status presentation.

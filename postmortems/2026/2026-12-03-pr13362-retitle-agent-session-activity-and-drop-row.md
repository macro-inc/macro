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
source: backfilled
---

# fix(agents): retitle agent session activity and drop row counts and live dot

[#13362](https://github.com/macro-inc/macro/pull/13362), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The agent session side panel's activity section should read as agent activity and show less chrome per row.

## Fix

Retitle the section "Agent Activity (N)", drop each row's step count and the timeline it opened (rows keep icon, title, latest step like "Edited (x3)", and time), and remove the pulsing Live indicator. Also unbreaks the teammate package on main, whose about context still passed a removed schedule-name list, by filtering on the schedules' `internal` mark.

## How it was found

_not recorded_

## Prevention

Updated the section's unit tests (title, no per-row expander) and its Playwright browser test, both passing on desktop and mobile; `bun run check` passes in packages/teammate and packages/starter-agent. Before/after screenshots from the feature's browser-test harness, desktop and phone, light and dark, are below.

| | Before | After |
| --- | --- | --- |
| Desktop, light |  |  |
| Desktop, dark |  |  |
| Phone, light |  |  |
| Phone, dark |  |  |

## Prior art

_not recorded_

---
pr: 13280
title: "fix(agent-screen): same-tab drives, a phone screen at fit, no scrim over a narrow DM"
date: 2026-12-03
area: "agent-screen"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-screen/core/geometry.test.ts"
  - "apps/web/src/features/agent-screen/core/geometry.ts"
  - "apps/web/src/features/agent-screen/primitives/screen-input.test.ts"
  - "apps/web/src/features/agent-screen/primitives/screen-input.ts"
  - "apps/web/src/features/agent-screen/primitives/screen-session.test.ts"
  - "apps/web/src/features/agent-screen/primitives/screen-session.ts"
  - "apps/web/src/features/agent-screen/primitives/tab-drives.ts"
  - "apps/web/src/features/agent-screen/screen-user-action.ts"
  - "apps/web/src/features/agent-screen/views/agent-screen.tsx"
  - "apps/web/src/features/agent-screen/views/mobile/agent-screen.tsx"
  - "apps/web/src/features/agent-screen/views/shared/screen-controls.tsx"
  - "apps/web/src/features/teammate-sidebar/AGENTS.md"
  - "apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts"
  - "apps/web/src/features/teammate-sidebar/context/teammate-sidebar.tsx"
  - "apps/web/src/features/teammate-sidebar/views/panes/computer-pane.tsx"
  - "apps/web/src/features/teammate-sidebar/views/teammate-sidebar-panel.tsx"
  - "apps/web/src/features/teammate-sidebar/views/teammate-sidebar.tsx"
  - "docs/agent-guide/agent-screen.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(agent-screen): same-tab drives, a phone screen at fit, no scrim over a narrow DM

[#13280](https://github.com/macro-inc/macro/pull/13280), merged 2026-12-03.

## Symptom

A screen opened from a teammate panel could report that control belonged to another tab when it was the same tab. On phones the screen started cropped, and narrow DM panels could open over the conversation automatically.

## Root cause

Screen views did not share local drive identity. Phone geometry used a fill default, and narrow sidebar state inherited the wide pane's visibility preference.

## Fix

`tab-drives.ts` registers held leases within the tab and supports transferring control to an opened screen. The phone view uses fit geometry, and the narrow teammate panel starts hidden and opens without a scrim.

## How it was found

_not recorded_

## Prevention

The geometry and screen tests cover fit and control handoff. `apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts` covers narrow panel behavior.

## Prior art

None found.

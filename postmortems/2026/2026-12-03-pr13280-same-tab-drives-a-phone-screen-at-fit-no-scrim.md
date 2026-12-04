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
source: backfilled
---

# fix(agent-screen): same-tab drives, a phone screen at fit, no scrim over a narrow DM

[#13280](https://github.com/macro-inc/macro/pull/13280), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Three problems with an agent teammate's screen and right panel:

- After Take over from the teammate panel's picture, the screen's own split in the same tab said "You're driving in another tab", and input there went nowhere.
- On a phone, the screen opened filling a portrait stage, which put a desktop at close to three times its fitted size (about 280%) and cut most of it off, on opening and again after taking over.
- In a split too narrow to dock it, the teammate panel opened over the DM by itself, under a grey scrim.

## Fix

- Each screen view registers the drive (lease id) it holds for the browser tab (`agent-screen/primitives/tab-drives.ts`). Another view of the same computer in that tab now reads "You're driving" with Take over here, never "another tab". Opening the screen from the panel while driving there moves the drive to the screen split, as a pop-out already does (`continueDriving`).
- The phone viewer starts at fit, with the whole picture across the phone's width, and stays there through take-overs and resizes. Pinch and the zoom control still zoom in. The portrait "fill" start is removed.
- In a narrow pane the teammate panel starts hidden, whatever a wide pane remembers. The header button opens it over the conversation without a scrim, and a click beside it closes it.

Docs: `docs/agent-guide/agent-screen.md`, `docs/agent-guide/channels.md`, `features/teammate-sidebar/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-screen/core/geometry.test.ts`
- `apps/web/src/features/agent-screen/primitives/screen-input.test.ts`
- `apps/web/src/features/agent-screen/primitives/screen-session.test.ts`
- `apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts`

## Prior art

_not recorded_

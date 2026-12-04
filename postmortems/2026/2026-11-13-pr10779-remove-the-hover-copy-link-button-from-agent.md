---
pr: 10779
title: "fix(agents): remove the hover copy-link button from agent activity rows"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-session-activity/browser-test/stubs.tsx"
  - "apps/web/src/features/agent-session-activity/browser-test/vite.config.ts"
  - "apps/web/src/features/agent-session-activity/components/activity-row.tsx"
  - "apps/web/src/features/agent-session-activity/views/agent-activity-section.test.tsx"
  - "apps/web/src/features/agent-session-activity/views/agent-activity-section.tsx"
  - "apps/web/src/lib/i18n/locales/en/agent-work.ts"
severity: user-facing
source: backfilled
---

# fix(agents): remove the hover copy-link button from agent activity rows

[#10779](https://github.com/macro-inc/macro/pull/10779), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

In the agent session's activity panel, each row showed a copy-link button only on hover, and it covered the row's time and text.

## Fix

- Remove the button, its handler, and the `agentWork.copyLink` string.
- Keep the row's time visible on hover (it was hidden to make room for the button).
- Drop the now-unused `useCopyLink` mocks and stubs in the tests.

Macro agent session: https://macro.com/app/agent/cb0f8e4d-e4b2-59ac-8805-3c65a7524a8e

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-session-activity/browser-test/stubs.tsx`
- `apps/web/src/features/agent-session-activity/browser-test/vite.config.ts`
- `apps/web/src/features/agent-session-activity/views/agent-activity-section.test.tsx`

## Prior art

_not recorded_

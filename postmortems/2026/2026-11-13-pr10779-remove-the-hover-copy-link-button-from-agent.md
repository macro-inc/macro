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
source: enriched
---

# fix(agents): remove the hover copy-link button from agent activity rows

[#10779](https://github.com/macro-inc/macro/pull/10779), merged 2026-11-13.

## Symptom

Hovering a row in agent session activity showed a copy-link button over the timestamp and text.

## Root cause

`ActivityRow` rendered the action on hover and hid the time to make room for it.

## Fix

Remove the copy action and handler from `activity-row.tsx` and `agent-activity-section.tsx`. Keep the timestamp visible during hover and remove unused text and mocks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

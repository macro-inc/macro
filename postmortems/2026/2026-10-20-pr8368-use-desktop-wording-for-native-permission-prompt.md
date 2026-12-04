---
pr: 8368
title: "fix(notifications): use desktop wording for native permission prompt"
date: 2026-10-20
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(notifications): use desktop wording for native permission prompt

[#8368](https://github.com/macro-inc/macro/pull/8368), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Desktop users see “Enable Browser Notifications” even though Enable already requests native notification permissions.

## Fix

- Show “Enable Desktop Notifications” in the desktop app, preserving the existing native permission flow and browser wording on the web.
- Document the platform-specific prompt in the web and settings guides.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

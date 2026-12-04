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
source: enriched
---

# fix(notifications): use desktop wording for native permission prompt

[#8368](https://github.com/macro-inc/macro/pull/8368), merged 2026-10-20.

## Symptom

The desktop app asked users to enable browser notifications, although its Enable action requested native permission.

## Root cause

`NotificationToastTrigger` used the same title across platforms.

## Fix

In `BrowserNotificationModal.tsx`, select the desktop title when running on desktop and keep the browser title on the web. The existing permission actions are preserved.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

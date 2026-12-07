---
pr: 9879
title: "fix(notifications-inbox): open calendar events beside the list"
date: 2026-11-05
area: "notifications-inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/components/notifications-breadcrumb.tsx"
  - "apps/web/src/features/notifications-inbox/context/notifications-calendar-context.ts"
  - "apps/web/src/features/notifications-inbox/notifications-calendar-preview.ts"
  - "apps/web/src/features/notifications-inbox/notifications-inbox.tsx"
  - "apps/web/src/features/notifications-inbox/route-views.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-calendar-pane.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/routes/app-router-view.tsx"
  - "apps/web/src/routes/lazy-route-views.ts"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications-inbox): open calendar events beside the list

[#9879](https://github.com/macro-inc/macro/pull/9879), merged 2026-11-05.

## Symptom

Opening a calendar reminder or join request from Notifications replaced the whole view.

## Root cause

Calendar rows used the general open handler instead of a route nested under Notifications.

## Fix

Add `notificationsCalendarRoute` and the controller in `notifications-calendar-preview.ts`. Render the aimed calendar in the content pane, leaving the list beside it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

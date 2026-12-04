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
source: backfilled
---

# fix(notifications-inbox): open calendar events beside the list

[#9879](https://github.com/macro-inc/macro/pull/9879), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

In the unified Notifications view, choosing a calendar event or a join request replaced the whole view with the Calendar. Every other kind of notification opens in the view's content area beside the list.

## Fix

Home already shows calendar events inline through its own `home/calendar/:period` route. Notifications now does the same:

```
/app/notifications                      list + preview pane (block preview or empty state)
/app/notifications/calendar/week?…      list + Calendar view aimed at the event
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

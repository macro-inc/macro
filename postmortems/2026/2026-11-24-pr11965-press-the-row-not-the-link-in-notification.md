---
pr: 11965
title: "fix(notifications): press the row, not the link, in notification previews"
date: 2026-11-24
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/entity/extractors-notification/notification-content.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/preview-links.browser.e2e.ts"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/preview-links.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/components/notification-row.test.tsx"
  - "apps/web/src/features/notifications-inbox/components/notification-row.tsx"
  - "apps/web/src/features/notifications-inbox/components/notification-stack-item.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications): press the row, not the link, in notification previews

[#11965](https://github.com/macro-inc/macro/pull/11965), merged 2026-11-24.

## Symptom

Clicking or tapping a link in notification preview text could follow the link instead of
opening the notification.

## Root cause

Notification rows, stacked items, and Home cards rendered interactive `StaticMarkdown`
previews.

## Fix

`apps/web/src/features/notifications-inbox/components/notification-row.tsx` and
`notification-stack-item.tsx` make preview markdown inert. The shared notification
content and touch Home card layouts do the same, so pointer events activate the
enclosing notification.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/notifications-inbox/browser-test/preview-links.browser.e2e.ts`
covers pointer and modified clicks in inbox rows and stacks. The touch Home
`preview-links.browser.e2e.ts` covers tapping the row.

## Prior art

None found.

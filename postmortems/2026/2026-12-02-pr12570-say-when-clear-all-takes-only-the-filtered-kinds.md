---
pr: 12570
title: "fix(notifications): say when Clear all takes only the filtered kinds"
date: 2026-12-02
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/AGENTS.md"
  - "apps/web/src/features/notifications-inbox/components/inbox-clear-drawer.tsx"
  - "apps/web/src/features/notifications-inbox/components/inbox-clear-menu.test.tsx"
  - "apps/web/src/features/notifications-inbox/components/inbox-clear-menu.tsx"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-filters.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-filters.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/notifications-inbox.ts"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications): say when Clear all takes only the filtered kinds

[#12570](https://github.com/macro-inc/macro/pull/12570), merged 2026-12-02.

## Symptom

The Notifications menu said Clear all even when the action would only clear the filtered types.

## Root cause

The clear operation honored type filters, but its menu and drawer labels did not reflect that scope.

## Fix

Show the active kinds and label the bulk actions as filtered in `InboxClearMenu` and `InboxClearDrawer`. Limit the per-kind list to filtered kinds.

## How it was found

_not recorded_

## Prevention

Cover copy and scope in `inbox-clear-menu.test.tsx` and `inbox-filters.test.ts`.

## Prior art

None found.

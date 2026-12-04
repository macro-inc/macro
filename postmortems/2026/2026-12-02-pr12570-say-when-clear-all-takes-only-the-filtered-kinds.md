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
source: backfilled
---

# fix(notifications): say when Clear all takes only the filtered kinds

[#12570](https://github.com/macro-inc/macro/pull/12570), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

With a type filter on in Notifications, Clear today, Clear all and Clear by
kind already clear only the filtered kinds (`clearFor`), but the menu said
plain "Clear all", which reads as the whole inbox. Someone filtered to
Mentions had no way to tell from the menu that their other notifications
would stay.

## Fix

- While a type filter is on, the clear menu (desktop `InboxClearMenu`) and the
  touch sheet (`InboxClearDrawer`) open with a line under the filter's funnel
  that names what a clear takes: "Filtered to Mentions and Replies". Past three
  kinds it names two and counts the rest ("Mentions, Replies, and 4 more"),
  in the filter menu's order.
- The two bulk choices read "Clear today’s filtered" and "Clear all filtered"
  ("… filtered unread" under Unread). Naming the kinds inside each label was
  rejected: it ran long and wrapped in the menu.
- Clear by kind lists only the filtered kinds and is left out when one kind is
  filtered, since it would repeat Clear all. Under Unread its heading reads
  "Clear unread by kind".
- With no type filter on, the menu and sheet are unchanged.
- The menu and sheet share the label helpers, which take the filtered kinds
  instead of the old `isShown` callback (removed from the filter primitive).
- New `inbox-clear-menu.test.tsx` covers no filter, one kind (and that Clear
  all filtered still sends `{ kind: 'all' }`), several kinds under Unread, and
  the "and N more" line. The inbox guide and the notifications agent guide
  describe the new labels.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/components/inbox-clear-menu.test.tsx`
- `apps/web/src/features/notifications-inbox/primitives/inbox-filters.test.ts`

## Prior art

_not recorded_

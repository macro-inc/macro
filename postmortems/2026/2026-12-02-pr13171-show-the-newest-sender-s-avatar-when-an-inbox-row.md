---
pr: 13171
title: "fix(notifications): show the newest sender's avatar when an inbox row updates"
date: 2026-12-02
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/entity/extractors-notification/notification-sender-icon.tsx"
  - "apps/web/src/features/entity/tests/notification-sender-icon.test.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/reaction-avatar.browser.e2e.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): show the newest sender's avatar when an inbox row updates

[#13171](https://github.com/macro-inc/macro/pull/13171), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

When someone reacted to a message on a Notifications inbox row that was already on screen, the row named the new reactor but kept showing the previous sender's avatar. A row stays mounted while its newest notification, and so its sender, changes; the avatar did not follow.

## Fix

`NotificationSenderIcon` drew the single sender from a non-keyed `<Match>`, whose function child runs once while its condition stays truthy. A change from one sender to another (both truthy) never reached the `UserIcon`. The `<Match>` is now keyed, so it redraws when the sender changes, and the sender list keeps its identity while it names the same senders, so a newer notification from the same person leaves the avatar mounted.

```
row's newest notification:  teammate ──▶ new reactor
name   (describeInboxCard)  teammate ──▶ new reactor
avatar (before)             teammate ──▶ teammate     ✗
avatar (after)              teammate ──▶ new reactor
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/tests/notification-sender-icon.test.tsx`
- `apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx`
- `apps/web/src/features/notifications-inbox/browser-test/reaction-avatar.browser.e2e.ts`

## Prior art

_not recorded_

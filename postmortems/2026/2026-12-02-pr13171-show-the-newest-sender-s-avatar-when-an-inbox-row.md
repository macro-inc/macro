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
source: enriched
---

# fix(notifications): show the newest sender's avatar when an inbox row updates

[#13171](https://github.com/macro-inc/macro/pull/13171), merged 2026-12-02.

## Symptom

A mounted notification row could show the latest reactor's name with the previous sender's avatar.

## Root cause

`NotificationSenderIcon` used a non-keyed `Match`. Its child stayed mounted while a sender remained present, even when the sender changed.

## Fix

The sender match is keyed on the sender identity, and the sender list is stabilized when it represents the same identities. A changed sender now reaches the icon.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/entity/tests/notification-sender-icon.test.tsx` and the notifications inbox's `reaction-avatar.browser.e2e.ts` cover changes to an already visible row.

## Prior art

None found.

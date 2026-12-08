---
pr: 1939
title: "fix(soup): fix display name reactivity in notificaiton stacks"
date: 2026-03-13
area: "soup"
crates: []
paths:
  - "js/app/packages/entity/src/extractors-notification/notification-description.tsx"
severity: user-facing
source: enriched
---

# fix(soup): fix display name reactivity in notificaiton stacks

[#1939](https://github.com/macro-inc/macro/pull/1939), merged 2026-03-13.

## Symptom

Sender names in a notification stack could stay stale when the senders changed.

## Root cause

In `js/app/packages/entity/src/extractors-notification/notification-description.tsx`, `NotificationDescription` evaluated the primary and secondary sender IDs when setting up the name lookups.

## Fix

Read the sender IDs through functions when resolving the display names. That makes both names follow changes to the stack's sender IDs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

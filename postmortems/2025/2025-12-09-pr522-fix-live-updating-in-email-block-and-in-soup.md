---
pr: 522
title: "fix(emails/soup): fix live updating in email block and in soup"
date: 2025-12-09
area: "emails/soup"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/notifications/notification-helpers.ts"
  - "js/app/packages/notifications/notification-source.ts"
severity: user-facing
source: backfilled
---

# fix(emails/soup): fix live updating in email block and in soup

[#522](https://github.com/macro-inc/macro/pull/522), merged 2025-12-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This pr's fixes live updating for emails in both the unified list and in email-block.

Two issues where causing this:
- The notification source effect was wrong, it runs on old notifications that get fetched, not just just new ones.
- The email notification type mapping was incorrect.

I'm not quite happy with the current invalidation pattern, as we continue to build out our own sync-engine we can establish some better patterns.

Ideally we define an interface that represents incoming invalidations, and we pass it to the query client provider. The query client provider mounts a single effects that handles
incoming invalidation messages and maps them to the correct resource and does some smarter reconciliation.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

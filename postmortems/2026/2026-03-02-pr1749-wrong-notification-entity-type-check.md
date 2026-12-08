---
pr: 1749
title: "fix(soup): wrong notification entity type check"
date: 2026-03-02
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: enriched
---

# fix(soup): wrong notification entity type check

[#1749](https://github.com/macro-inc/macro/pull/1749), merged 2026-03-02.

## Symptom

Email-thread notifications could leave the affected Soup item stale.

## Root cause

`useSoupNotificationInvalidators` matched the notification type `email` where the thread
type was `email_thread`. Its invalidation path also targeted the entire entity query.

## Fix

`js/app/packages/app/component/next-soup/soup-view/soup-view.tsx` recognizes
`email_thread` and invalidates the specific entity ID.
`js/app/packages/queries/soup/normalized-cache/operations.ts` logs failures to refetch a
single item.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1744](https://github.com/macro-inc/macro/pull/1744): Also addresses reactive updates for email threads in Soup.

---
pr: 6576
title: "fix(inbox): bucket live-notified rows by notification time when the server sort is off"
date: 2026-09-17
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/inbox-view/queries/inbox-query.ts"
  - "apps/web/src/features/inbox-view/queries/inbox-results.test.ts"
  - "apps/web/src/features/inbox-view/queries/inbox-results.ts"
severity: user-facing
source: enriched
---

# fix(inbox): bucket live-notified rows by notification time when the server sort is off

[#6576](https://github.com/macro-inc/macro/pull/6576), merged 2026-09-17.

## Symptom

A newly notified Home row could appear in an old date section until a refetch.

## Root cause

`inboxGroupTimestamp` used `notifiedAt` only when the capability for server-side notification sorting was enabled.

## Fix

Identify notification tabs with `inboxTabIsNotificationFeed` in `inbox-query.ts`. Use a row's notification timestamp in `inbox-results.ts` even when the server sort is disabled.

## How it was found

_not recorded_

## Prevention

`inbox-results.test.ts` checks bucket placement with a notification stamp and server sorting off.

## Prior art

- [#6158](https://github.com/macro-inc/macro/pull/6158): put server-side notification sorting behind the flag that also gated client grouping.

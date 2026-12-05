---
pr: 4434
title: "fix(inbox): various fixes"
date: 2026-07-01
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/InboxCard.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/InboxListEntity.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "js/app/packages/core/component/Resize/Resize.tsx"
  - "js/app/packages/core/component/Resize/types.ts"
severity: user-facing
source: enriched
---

# fix(inbox): various fixes

[#4434](https://github.com/macro-inc/macro/pull/4434), merged 2026-07-01.

## Symptom

The inbox list and preview stayed side by side in narrow splits.

## Root cause

The inbox layout lacked a width-based direction switch, and `Resize` captured `direction` at initialization and registered panels before measurement was available.

## Fix

`soup-view.tsx` stacks the inbox list and preview in narrow panels. `Resize.tsx` observes direction and waits for nonzero measured size before registration. The inbox card layout also moves the unread dot and adjusts copy and icons.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#478](https://github.com/macro-inc/macro/pull/478): Addressed split panel registration timing.

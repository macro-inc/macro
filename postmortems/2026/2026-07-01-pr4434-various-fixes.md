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
source: backfilled
---

# fix(inbox): various fixes

[#4434](https://github.com/macro-inc/macro/pull/4434), merged 2026-07-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Moves unread dot next to title
- Fixes copy/messages for channels
- Updates Resize to be reactive to direction
- Fixes Resize to register once root element being measured by `createElementSize` has > 0 size so that target is accounted for
- Fixes icon sizes
- Makes layout of list and preview panel vertical for inbox view on narrow splits

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

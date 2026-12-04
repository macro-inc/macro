---
pr: 11972
title: "fix(crm): open a file stored without a type as a file, not a note"
date: 2026-11-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-route.test.ts"
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/route-views.test.tsx"
  - "apps/web/src/features/crm/views/item-detail.test.tsx"
  - "apps/web/src/features/crm/views/item-detail.tsx"
severity: user-facing
source: backfilled
---

# fix(crm): open a file stored without a type as a file, not a note

[#11972](https://github.com/macro-inc/macro/pull/11972), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A document stored without a file type, such as some imported email attachments, opened from a record's Files tab in the Markdown viewer and showed "This document couldn't be displayed", because Customers filled the missing type with `md`. The item URL, the route's claim and reference, and the item viewer now take the type through `fileTypeToBlockName`, so such a file opens in the unknown-file (download) view as it does everywhere else; notes store `md` and still open as notes. A Customers item URL typed without a file type now opens that same unknown-file view instead of guessing Markdown.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/crm-route.test.ts`
- `apps/web/src/features/crm/route-adapter.test.tsx`
- `apps/web/src/features/crm/route-views.test.tsx`
- `apps/web/src/features/crm/views/item-detail.test.tsx`

## Prior art

_not recorded_

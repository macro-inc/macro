---
pr: 5970
title: "fix(soup): fix shift click soup crash"
date: 2026-08-26
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): fix shift click soup crash

[#5970](https://github.com/macro-inc/macro/pull/5970), merged 2026-08-26.

## Symptom

Shift-clicking the Soup selection anchor itself could freeze the view.

## Root cause

`SoupViewListContent` used a range loop whose increment was zero when the anchor and clicked index matched. A stale anchor could also index beyond the current rows.

## Fix

Toggle the item directly for a zero-length range. Check that a row exists before inspecting its selection status.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 2360
title: "fix(soup): Email pagination"
date: 2026-04-03
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/models_pagination/src/cursor.rs"
  - "rust/cloud-storage/models_soup/src/item.rs"
  - "rust/cloud-storage/soup/src/domain/service.rs"
severity: user-facing
source: backfilled
---

# fix(soup): Email pagination

[#2360](https://github.com/macro-inc/macro/pull/2360), merged 2026-04-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes email thread pagination in soup by addressing two issues:

- **Cursor timestamp mismatch**: Email threads were using `updated_at`/`created_at`/`viewed_at` (depending on sort method) for cursor construction, but the email SQL query sorts and paginates by `effective_ts` (aliased as `sort_ts`). This mismatch caused the cursor to point to the wrong position, leading to repeated or skipped results. Now email threads always use `sort_ts` for cursor values.

- **Premature end-of-pagination**: The soup paginator uses `len < limit` to determine the last page. But email queries use `CROSS JOIN LATERAL` which can filter out threads after the inner `LIMIT` is applied (e.g. when message-level filters like importance classification eliminate threads). This made the paginator think there were no more results when there were. Added `ensure_cursor()` on `PaginatedCursor` that forces a cursor when the response contains email threads, preventing premature pagination termination.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

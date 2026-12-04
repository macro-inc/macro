---
pr: 10364
title: "fix(entity): keep the delete dialog from opening a file preview on open"
date: 2026-11-12
area: "entity"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/bulk-edit/BulkEditEntityModal.focus.test.tsx"
  - "apps/web/src/features/entity/bulk-edit/BulkEditEntityModal.tsx"
severity: user-facing
source: backfilled
---

# fix(entity): keep the delete dialog from opening a file preview on open

[#10364](https://github.com/macro-inc/macro/pull/10364), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The item delete dialog autofocused its first tab stop, an item chip whose hover card opens on focus, so the file preview appeared without a hover and closed on the next mouse move. The delete view now focuses the dialog itself when it opens.

Fixes https://github.com/macro-inc/macro/issues/7569

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/bulk-edit/BulkEditEntityModal.focus.test.tsx`

## Prior art

_not recorded_

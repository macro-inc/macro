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
source: enriched
---

# fix(entity): keep the delete dialog from opening a file preview on open

[#10364](https://github.com/macro-inc/macro/pull/10364), merged 2026-11-12.

## Symptom

Opening the delete item dialog could immediately display a file preview.

## Root cause

The dialog's initial focus landed on an item chip whose hover card opens on focus.

## Fix

Handle opening autofocus in `BulkEditEntityModal.tsx` for the delete view. Focus the dialog content itself so the chip does not open its preview.

## How it was found

A user report was reproduced in a component test using the real dialog and hover card.

## Prevention

Add `BulkEditEntityModal.focus.test.tsx` to assert dialog focus and absence of the preview.

## Prior art

None found.

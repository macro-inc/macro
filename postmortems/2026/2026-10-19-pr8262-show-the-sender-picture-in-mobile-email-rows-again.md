---
pr: 8262
title: "fix(email): show the sender picture in mobile email rows again"
date: 2026-10-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/composed/ListEntity.tsx"
  - "apps/web/src/features/entity/composed/list-entity/email-row-layout.test.ts"
  - "apps/web/src/features/entity/composed/list-entity/email-row-layout.ts"
  - "apps/web/src/features/entity/composed/list-entity/narrow-email-layout.tsx"
  - "apps/web/src/features/entity/composed/list-entity/shared.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): show the sender picture in mobile email rows again

[#8262](https://github.com/macro-inc/macro/pull/8262), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Email rows on phones lost the sender's picture. The compact stacked rows added for a narrow desktop Email list (#8242) matched every row in the `inbox` layout, touch included, ahead of the touch email row that shows the picture, and gave those rows the desktop full-bleed band.

## Fix

- The compact row and its full-bleed styling apply only off touch devices (`usesCompactEmailRow` in `list-entity/email-row-layout.ts`). Phones render their email row with the sender's picture again; a narrow desktop list, such as Email beside its reading pane, keeps the compact row without pictures.
- The `inbox` layout's doc comment says which devices use it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/composed/list-entity/email-row-layout.test.ts`

## Prior art

_not recorded_

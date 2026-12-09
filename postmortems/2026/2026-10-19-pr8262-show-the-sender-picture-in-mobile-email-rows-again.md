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
source: enriched
---

# fix(email): show the sender picture in mobile email rows again

[#8262](https://github.com/macro-inc/macro/pull/8262), merged 2026-10-19.

## Symptom

Phone email rows lost the sender's picture.

## Root cause

The narrow desktop Inbox row condition matched touch devices before the touch email row could render.

## Fix

`email-row-layout.ts` limits the compact variant to non-touch devices. `ListEntity.tsx` applies the compact styling using the same check.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/entity/composed/list-entity/email-row-layout.test.ts` covers touch and desktop row selection.

## Prior art

- [#8242](https://github.com/macro-inc/macro/pull/8242): added the compact desktop row that matched mobile inadvertently.

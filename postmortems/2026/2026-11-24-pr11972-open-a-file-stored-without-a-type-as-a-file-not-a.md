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
source: enriched
---

# fix(crm): open a file stored without a type as a file, not a note

[#11972](https://github.com/macro-inc/macro/pull/11972), merged 2026-11-24.

## Symptom

Opening a file without a stored type from a CRM record could lead to a Markdown display error.

## Root cause

The CRM route and viewer defaulted an absent file type to `md`.

## Fix

Use `fileTypeToBlockName` in the CRM route, claim, and viewer. Missing types now use the downloadable unknown-file view, while stored Markdown still opens as a note.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/crm/crm-route.test.ts`, `route-adapter.test.tsx`, `route-views.test.tsx`, and `views/item-detail.test.tsx` for untyped files.

## Prior art

- [#11960](https://github.com/macro-inc/macro/pull/11960): It introduced opening record files in their own viewer.

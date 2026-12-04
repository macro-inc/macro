---
pr: 12773
title: "fix(crm): open a pipeline's column menu as the column sheet on phones"
date: 2026-12-01
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/pipeline-adapter.test.tsx"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
severity: user-facing
source: backfilled
---

# fix(crm): open a pipeline's column menu as the column sheet on phones

[#12773](https://github.com/macro-inc/macro/pull/12773), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On a phone, a pipeline's column menu opened as a dropdown whose Change type submenu ran off the left edge of the screen. The pipeline page now wraps its records in `DatabasePageRecords`, as a database page does, so on touch its column menus open as the column sheet with Change type in the same sheet; desktop keeps the dropdown.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/pipeline-adapter.test.tsx`

## Prior art

_not recorded_

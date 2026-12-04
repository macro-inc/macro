---
pr: 6733
title: "fix(web): show rename-modal chips from the live item preview"
date: 2026-09-21
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/bulk-edit/components/EntityActionSelection.tsx"
  - "apps/web/src/lib/core/component/ItemPreview.tsx"
severity: user-facing
source: backfilled
---

# fix(web): show rename-modal chips from the live item preview

[#6733](https://github.com/macro-inc/macro/pull/6733), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The selection badge kept the name captured when the modal opened, so a rename left a stale chip.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

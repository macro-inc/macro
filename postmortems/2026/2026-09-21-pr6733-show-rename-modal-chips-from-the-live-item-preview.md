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
source: enriched
---

# fix(web): show rename-modal chips from the live item preview

[#6733](https://github.com/macro-inc/macro/pull/6733), merged 2026-09-21.

## Symptom

The rename modal's selected item chip could show the old name after a rename.

## Root cause

`EntityActionSelection.tsx` rendered the name from the entity snapshot captured when the modal opened.

## Fix

The chip uses `ItemPreview` with a stable entity ID and type, so it can display the current title. Reminders retain the selection badge path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

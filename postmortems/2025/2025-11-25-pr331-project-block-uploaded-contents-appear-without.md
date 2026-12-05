---
pr: 331
title: "fix: project block uploaded contents appear without refresh"
date: 2025-11-25
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/EntityActionsMenuItems.tsx"
  - "js/app/packages/app/component/EntityModal/MoveToProjectView.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/SoupContext.tsx"
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkMoveToProjectView.tsx"
  - "js/app/packages/block-project/component/Block.tsx"
  - "js/app/packages/block-project/component/ProjectCreateMenu.tsx"
  - "js/app/packages/core/component/EntityIcon.tsx"
  - "js/app/packages/core/component/TopBar/FileMenu.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
  - "js/app/packages/core/constant/PaywallState.tsx"
  - "js/app/packages/macro-entity/src/queries/project.ts"
severity: user-facing
source: enriched
---

# fix: project block uploaded contents appear without refresh

[#331](https://github.com/macro-inc/macro/pull/331), merged 2025-11-25.

## Symptom

Files uploaded into a folder did not appear in the folder view until refresh.

## Root cause

The upload completion paths in `js/app/packages/block-project/component/Block.tsx` did not invalidate the entity storage query cache.

## Fix

Both upload paths in `Block.tsx` invalidate `queryKeys.all.dss` after uploading so the cached folder contents can refresh. The change also standardizes folder terminology across the UI.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

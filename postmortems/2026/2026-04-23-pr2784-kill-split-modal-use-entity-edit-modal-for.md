---
pr: 2784
title: "fix(core): kill split modal, use entity edit modal for operations"
date: 2026-04-23
area: "core"
crates: []
paths:
  - "js/app/packages/app/component/bulk-edit-entity/BulkEditEntityModal.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkMoveToProjectView.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkRenameEntitiesView.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitContainer.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitFileMenu.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitLabel.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitModal.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitModalContext.tsx"
  - "js/app/packages/block-channel/component/Top.tsx"
  - "js/app/packages/entity/src/index.ts"
  - "js/app/packages/entity/src/utils/buildEntityData.ts"
  - "js/app/packages/entity/tests/buildEntityData.test.ts"
severity: user-facing
source: enriched
---

# fix(core): kill split modal, use entity edit modal for operations

[#2784](https://github.com/macro-inc/macro/pull/2784), merged 2026-04-23.

## Symptom

_not recorded_

## Root cause

Split operations used separate modal state and UI in `SplitModal.tsx` and `SplitModalContext.tsx`.

## Fix

`SplitFileMenu.tsx` uses `buildEntityData` to send the selected entity to the shared entity edit modal. The bulk move and rename views forward mutation errors to the modal caller, and the split-specific modal and context are removed.

## How it was found

_not recorded_

## Prevention

`js/app/packages/entity/tests/buildEntityData.test.ts` adds coverage for building entity data.

## Prior art

None found.

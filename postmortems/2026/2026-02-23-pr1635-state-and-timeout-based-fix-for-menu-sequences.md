---
pr: 1635
title: "fix(menus): state and timeout based fix for menu sequences"
date: 2026-02-23
area: "menus"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkEditEntityModal.tsx"
  - "js/app/packages/app/component/command/state.ts"
  - "js/app/packages/app/component/global-share-modal/GlobalShareModal.tsx"
  - "js/app/packages/app/component/property-edit-modal/state/propertyEditor.ts"
  - "js/app/packages/core/util/createControlledOpenSignal.ts"
severity: user-facing
source: enriched
---

# fix(menus): state and timeout based fix for menu sequences

[#1635](https://github.com/macro-inc/macro/pull/1635), merged 2026-02-23.

## Symptom

Closing a sequence of menus could return keyboard focus at the wrong point.

## Root cause

`createControlledOpenSignal.ts` stored a single previous focus element without tracking which menus were still open.

## Fix

Track focus owners and keep the initial return target until the final owner closes. Defer focus restoration and cancel it if another menu opens, and identify the launcher and affected modals in their signal options.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#221](https://github.com/macro-inc/macro/pull/221): Addressed focus restoration in the same controlled-open helper.

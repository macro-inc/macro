---
pr: 228
title: "fix(multi-select): return focus after delete modal close, better conditional checking"
date: 2025-11-20
area: "multi-select"
crates: []
paths:
  - "js/app/packages/app/component/SoupContext.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkEditEntityModal.tsx"
  - "js/app/packages/app/component/command/KonsoleItem.tsx"
  - "js/app/packages/core/hotkey/constants.ts"
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/util/sleep.ts"
severity: user-facing
source: enriched
---

# fix(multi-select): return focus after delete modal close, better conditional checking

[#228](https://github.com/macro-inc/macro/pull/228), merged 2025-11-20.

## Symptom

After the delete modal closed, keyboard focus did not return to the entity list. The Mark done shortcut could remain available for selections that could not use it.

## Root cause

In `SoupContext.tsx`, the post-delete flow updated the selected and highlighted IDs without focusing the virtualized row. The Mark done shortcut only checked whether the list was being viewed.

## Fix

The delete flow scrolls the next row into view and waits two animation frames before attempting to focus it. The Mark done shortcut now checks the action registry against the selected entities, and the command menu uses a shared selection-modification tag.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#201](https://github.com/macro-inc/macro/pull/201): It addressed which row the same entity list selects after a deletion.

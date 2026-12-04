---
pr: 10878
title: "fix(entity): raise the phone keyboard when Rename opens its drawer"
date: 2026-11-16
area: "entity"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/components/app/mobile/MobileCreateMenu.tsx"
  - "apps/web/src/components/app/mobile/MobilePageCreateButton.test.tsx"
  - "apps/web/src/components/app/mobile/MobilePageCreateButton.tsx"
  - "apps/web/src/features/calendar-view/components/focus-new-composer.test.ts"
  - "apps/web/src/features/calendar-view/components/focus-new-composer.ts"
  - "apps/web/src/features/calendar-view/components/use-forward-event-email.ts"
  - "apps/web/src/features/calendar-view/components/use-open-event-email.ts"
  - "apps/web/src/features/command/Launcher.test.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/email-compose/core/constants.ts"
  - "apps/web/src/features/entity/bulk-edit/BulkEditEntityModal.tsx"
  - "apps/web/src/features/entity/bulk-edit/BulkRenameEntitiesView.tsx"
  - "apps/web/src/features/entity/utils/rename-field-focus.ts"
  - "apps/web/src/features/projects/components/project-row-menu.tsx"
  - "apps/web/src/features/projects/components/rename-project-dialog.tsx"
  - "apps/web/src/features/projects/project-entity-actions.tsx"
  - "apps/web/src/features/task-composer/new-task-title-focus.ts"
  - "apps/web/src/features/task-composer/primitives/task-composer.ts"
  - "apps/web/src/lib/core/directive/focusInput.test.ts"
  - "apps/web/src/lib/core/directive/focusInput.trap.test.tsx"
  - "apps/web/src/lib/core/directive/focusInput.ts"
severity: user-facing
source: backfilled
---

# fix(entity): raise the phone keyboard when Rename opens its drawer

[#10878](https://github.com/macro-inc/macro/pull/10878), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

On phones, choosing Rename on an entity opened the rename drawer and focused its name field, but the iOS keyboard never appeared. The drawer mounts after the tap, so its focus lands outside the user gesture, and iOS raises the keyboard only for a focus made inside the tap. Share already holds the keyboard with `triggerFocusInput`'s stand-in input; Rename did not.

The step Rename needs (wait for the field this tap opens, skipping any already on the page) was already written out twice, for the new task title and the calendar email composer.

## Fix

- `focusInput.ts`: `triggerFocusNewElement(selector, { touchOnly })` focuses the next element matching the selector to mount, through `triggerFocusInput`. Matches already on the page (a closing sheet's field, an open composer's To field) are skipped, and it does nothing while another stand-in holds the keyboard.
- The rename openers call it in the tap with `RENAME_FIELD_SELECTOR`, touch only: `openBulkEditModal` / `openOwnedBulkEditModal` for the `rename` view (list long-press drawers, split title menus, Drive folders, bulk rename), `openProjectEntityAction` for project rows in shared lists, and the project row and detail menus. `BulkRenameEntitiesView` and `RenameProjectDialog` mark their name inputs; their existing `onFocus` select keeps the name selected.
- The task title and calendar email callers use it too, replacing `raiseKeyboardForNewTaskTitle` and `focusNewComposerTo`. Their selectors and touch gating are unchanged; the calendar callers gain the stand-in guard the others already had.
- The stand-in carries Kobalte's top-layer attribute. A Kobalte context menu is still open while its item runs, and its focus trap pulled focus off the stand-in, so Rename from a Drive folder's long-press menu got no keyboard.
- Desktop is unchanged: the rename and task title calls are touch only.
- `.agents/rules/web/mobile.md` names the helper and the selectors.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/MobilePageCreateButton.test.tsx`
- `apps/web/src/features/calendar-view/components/focus-new-composer.test.ts`
- `apps/web/src/features/command/Launcher.test.tsx`
- `apps/web/src/lib/core/directive/focusInput.test.ts`
- `apps/web/src/lib/core/directive/focusInput.trap.test.tsx`

## Prior art

_not recorded_

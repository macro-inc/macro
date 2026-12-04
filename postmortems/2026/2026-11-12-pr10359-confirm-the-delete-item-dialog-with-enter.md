---
pr: 10359
title: "fix(entity): confirm the delete item dialog with Enter"
date: 2026-11-12
area: "entity"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/bulk-edit/BulkDeleteDialog.keyboard.test.tsx"
  - "apps/web/src/features/entity/bulk-edit/BulkDeleteView.tsx"
  - "apps/web/src/features/entity/bulk-edit/BulkEditEntityModal.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(entity): confirm the delete item dialog with Enter

[#10359](https://github.com/macro-inc/macro/pull/10359), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

In the Delete item dialog, pressing Enter no longer deleted the item. It opened the item behind the dialog instead. Task: https://macro.com/app/task/01a1cb96-1a23-7dc4-bbbf-4493bbce5a95

This broke in #6610, which restyled the item action dialogs. Before that change, `BulkDeleteView` focused its Delete button on mount. #6610 removed that and added `EntityActionSelection`, whose item chips (`ItemPreview`) are buttons that open the item and sit ahead of the footer. Kobalte focuses the first tabbable element on open, so focus landed on a chip.

Every item delete that goes through `openBulkEditModal({ view: 'delete' })` uses this dialog: tasks, documents, channels, chats and the other list items, plus routines, Drive folders and the database top bar.

## Fix

- `BulkEditEntityModal` focuses the Delete button when the delete view opens. Enter then confirms through the focused button, and Escape still cancels. #10364 already moved the opening focus onto the dialog itself so a chip's preview card doesn't open; this keeps that step and then moves focus on to Delete. Focus reaches Delete after the keystroke that opened the dialog, as Kobalte's own autofocus does. A menu item chosen with Enter opens the dialog during that keydown, so focusing Delete straight away would let the same keypress confirm the delete. Phone sheets stay focused on the dialog, so a screen reader starts on the sheet rather than on the destructive action.
- The Delete button ignores repeated Enter keydowns, so holding the Enter that opened the dialog doesn't repeat onto Delete and confirm it. Only a fresh press confirms.
- `BulkDeleteView` ignores presses while a delete is in flight, so a second press doesn't delete the same items again.
- `BulkDeleteDialog.keyboard.test.tsx` drives the real dialog from the keyboard. It covers Enter deleting once without opening the item, a second Enter while the delete is pending, the Enter that opened the dialog not deleting, a held Enter being cancelled on Delete, Escape cancelling, and focus on reopen.
- The agent guide's bulk delete section notes the keyboard behaviour.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/bulk-edit/BulkDeleteDialog.keyboard.test.tsx`

## Prior art

_not recorded_

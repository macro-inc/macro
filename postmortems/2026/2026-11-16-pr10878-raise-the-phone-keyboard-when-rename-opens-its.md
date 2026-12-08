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
source: enriched
---

# fix(entity): raise the phone keyboard when Rename opens its drawer

[#10878](https://github.com/macro-inc/macro/pull/10878), merged 2026-11-16.

## Symptom

On iOS, opening Rename focused the name field without opening the keyboard.

## Root cause

The rename field mounted after the tap, outside the user activation needed to raise the keyboard.

## Fix

Add `triggerFocusNewElement` to hold keyboard focus during the tap and hand it off to the next matching field. Use the helper for Rename and reuse it for task and calendar composer focus handoffs.

## How it was found

_not recorded_

## Prevention

Update the shared focus tests and mobile create and calendar focus tests for newly mounted fields.

## Prior art

None found.

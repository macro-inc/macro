---
pr: 8153
title: "fix(database): polish editing and keyboard navigation"
date: 2026-10-16
area: "database"
crates:
  - "agent_code_mode"
  - "code_execution"
  - "sdk-docs"
  - "web"
paths:
  - "apps/web/src/components/drag-drop/create-reorder.ts"
  - "apps/web/src/features/block-database/browser-test/api.browser.e2e.ts"
  - "apps/web/src/features/block-database/browser-test/api.tsx"
  - "apps/web/src/features/block-database/browser-test/open-fixture.ts"
  - "apps/web/src/features/block-database/browser-test/rapid.browser.e2e.ts"
  - "apps/web/src/features/block-database/browser-test/records.browser.e2e.ts"
  - "apps/web/src/features/block-database/browser-test/records.tsx"
  - "apps/web/src/features/block-database/component/Block.tsx"
  - "apps/web/src/features/block-database/component/TopBar.tsx"
  - "apps/web/src/features/database/components/add-column-button.tsx"
  - "apps/web/src/features/database/components/database-column-header.tsx"
  - "apps/web/src/features/database/components/database-table.test.tsx"
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/features/database/components/database-title.test.tsx"
  - "apps/web/src/features/database/components/database-title.tsx"
  - "apps/web/src/features/database/components/grid-cell.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/features/database/components/inline-rename.test.ts"
  - "apps/web/src/features/database/components/inline-rename.ts"
  - "apps/web/src/features/database/core/column-schema.ts"
  - "apps/web/src/features/database/core/grid-cell-editor.ts"
  - "apps/web/src/features/database/primitives/column-layout.ts"
  - "apps/web/src/features/database/primitives/database-controller.test.ts"
  - "apps/web/src/features/database/primitives/database-controller.ts"
  - "apps/web/src/features/database/views/database-records-view.test.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/ItemBin.tsx"
  - "crates/agent_code_mode/src/domain/operations.json"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "docs/agent-guide/databases.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityData.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityError.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityResponse.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityResponses.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/TrialEligibility.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/DeviceRequest.md"
severity: user-facing
source: backfilled
---

# fix(database): polish editing and keyboard navigation

[#8153](https://github.com/macro-inc/macro/pull/8153), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Database editing now keeps the typing cursor in the expected cell while saves are pending. Enter commits and immediately edits the cell below, including the new-record row. Enter after naming a column immediately edits its first cell. Rapid typing and Tab preserve the active draft when an earlier save infers the column type.

Columns appear and open for naming optimistically, dependent writes wait for creation, and failed creations roll back. Delete and Backspace clear selected cells. Empty cells stay blank, the active editor uses a lighter outline, the mention picker's View all action is simplified, and database titles follow explicit Rename behavior. Column menu presses cannot activate column dragging through portal event bubbling.

Rebased onto main, preserving its cell sizing, reference preview, and validation tooltip changes. Refreshed the generated SDK reference and code-mode SDK artifacts to resolve inherited CI failures. The database agent guide documents the editing behavior.

Validation:
- 176 focused frontend unit tests passed.
- Frontend type check, `just check`, and `git diff --check` passed.
- SDK reference generation check and all 5 SDK documentation tests passed; code-mode generation checks, type checking, and all 6 tests passed.
- Browser checks passed for rapid Tab entry, inference while editing, immediate Enter navigation with writes blocked, new rows, column naming, remote updates, resizing, and embedded record editing.
- The broader browser run had startup failures caused by `net::ERR_NETWORK_CHANGED`; the embedded-document expansion case passed on retry. An older unsafe-number browser assertion expects Tab to retain focus, while main's current implementation and unit tests deliberately allow navigation without saving the invalid draft. That main behavior is preserved.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/browser-test/api.browser.e2e.ts`
- `apps/web/src/features/block-database/browser-test/api.tsx`
- `apps/web/src/features/block-database/browser-test/open-fixture.ts`
- `apps/web/src/features/block-database/browser-test/rapid.browser.e2e.ts`
- `apps/web/src/features/block-database/browser-test/records.browser.e2e.ts`
- `apps/web/src/features/block-database/browser-test/records.tsx`
- `apps/web/src/features/database/components/database-table.test.tsx`
- `apps/web/src/features/database/components/database-title.test.tsx`
- `apps/web/src/features/database/components/grid-cell.test.tsx`
- `apps/web/src/features/database/components/inline-rename.test.ts`
- `apps/web/src/features/database/primitives/database-controller.test.ts`
- `apps/web/src/features/database/views/database-records-view.test.tsx`

## Prior art

_not recorded_

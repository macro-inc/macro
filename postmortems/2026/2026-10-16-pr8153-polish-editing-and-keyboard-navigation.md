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
source: enriched
---

# fix(database): polish editing and keyboard navigation

[#8153](https://github.com/macro-inc/macro/pull/8153), merged 2026-10-16.

## Symptom

Database editing could lose focus or the current draft while saves were pending. Enter did not always enter the next editable cell.

## Root cause

Pending saves and inferred column changes could disturb the active grid editor. Portal events from column menus could also bubble into drag handling.

## Fix

Update `database-table.tsx` and its column controls to advance editing on Enter, preserve drafts, and handle column creation optimistically with rollback. Add a DOM containment guard to `create-reorder.ts` and use explicit title rename behavior.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/database/components/database-table.test.tsx` and the `block-database/browser-test` editing cases cover rapid edits and keyboard navigation.

## Prior art

None found.
